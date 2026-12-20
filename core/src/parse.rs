//! The real parser: tokens to syntax tree. Port of proto/ley_proto/parser.py (same errors, same shapes).
use crate::ast::*;
use crate::lexer::{lex_line, scan_string, tokenize, Kind, Tok};
use crate::parser::split_top;
use crate::{is_reserved, LeyError, R};
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    static SITE: Cell<usize> = Cell::new(0);
}

fn new_site() -> usize {
    SITE.with(|s| {
        s.set(s.get() + 1);
        s.get()
    })
}

fn err<T>(msg: impl Into<String>, line: usize) -> R<T> {
    Err(LeyError::new(msg, line))
}

fn cs(s: &[char]) -> String {
    s.iter().collect()
}

// ---------------------------------------------------------------- text
fn parse_expr_str(s: &[char], line: usize) -> R<Expr> {
    let trimmed: Vec<char> = cs(s).trim().chars().collect();
    let (toks, _) = lex_line(&trimmed, line, 0)?;
    let mut toks: Vec<Tok> = toks.into_iter().map(|t| Tok { line, ..t }).collect();
    toks.push(Tok { kind: Kind::Newline, val: String::new(), line });
    toks.push(Tok { kind: Kind::Eof, val: String::new(), line });
    let mut p = Parser::new(toks);
    let e = p.expr()?;
    if p.kind(0) != Kind::Newline {
        return err(format!("unexpected {} inside {{ }}", p.describe()), line);
    }
    Ok(e)
}

pub fn parse_parts(s: &[char], line: usize) -> R<Vec<Part>> {
    let mut parts = Vec::new();
    let mut lit = String::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == '\\' {
            match s.get(i + 1) {
                Some('n') => lit.push('\n'),
                Some('"') => lit.push('"'),
                Some('\\') => lit.push('\\'),
                Some('{') => lit.push('{'),
                Some('}') => lit.push('}'),
                Some('|') => lit.push('|'),
                other => {
                    let shown = other.map(|c| c.to_string()).unwrap_or_default();
                    return err(format!("unknown escape `\\{}`", shown), line);
                }
            }
            i += 2;
        } else if c == '{' {
            let mut depth: i64 = 1;
            let mut j = i + 1;
            while j < s.len() && depth != 0 {
                if s[j] == '\\' {
                    j += 2;
                    continue;
                }
                if s[j] == '"' {
                    j = scan_string(s, j + 1, line)? + 1;
                    continue;
                }
                depth += (s[j] == '{') as i64 - (s[j] == '}') as i64;
                j += 1;
            }
            if depth != 0 {
                return err("a `{` in this text is never closed", line);
            }
            if !lit.is_empty() {
                parts.push(Part::Lit(std::mem::take(&mut lit)));
            }
            let end = j.saturating_sub(1).max(i + 1);
            parts.extend(interpolation_nodes(&s[i + 1..end.min(s.len())], line)?);
            i = j;
        } else if c == '}' {
            return err("a `}` in this text has no matching `{` (write `\\}` for a literal brace)", line);
        } else {
            lit.push(c);
            i += 1;
        }
    }
    if !lit.is_empty() {
        parts.push(Part::Lit(lit));
    }
    Ok(parts)
}

fn cond_part(p: &[char], line: usize, first: bool) -> R<(Expr, Vec<Part>)> {
    let body = &p[(if first { 3 } else { 8 }).min(p.len())..];
    let head = split_top(body, ':')?;
    if head.len() < 2 {
        return err("`{if ...}` needs a `:` after the condition", line);
    }
    let rest: Vec<String> = head[1..].iter().map(|h| cs(h)).collect();
    let mut joined: Vec<char> = rest.join(":").chars().collect();
    if joined.first() == Some(&' ') {
        joined.remove(0); // `{if c: text}`: the one space after the colon is not part of the text
    }
    Ok((parse_expr_str(&head[0], line)?, parse_parts(&joined, line)?))
}

fn trim_one_space(s: &[char]) -> Vec<char> {
    if s.first() == Some(&' ') { s[1..].to_vec() } else { s.to_vec() }
}

/// One `{...}` in a text. `bold`, `italic`, `link` and `option` become plain parts; `once` is a variant of its own.
fn interpolation_nodes(body: &[char], line: usize) -> R<Vec<Part>> {
    let b: Vec<char> = cs(body).trim().chars().collect();
    let bs = cs(&b);
    for (word, pre, post) in [("bold", "**", "**"), ("italic", "_", "_")] {
        let tag = format!("{}:", word);
        if bs.starts_with(&tag) {
            let rest = trim_one_space(&b[tag.chars().count()..]);
            let mut out = vec![Part::Lit(pre.chars().collect())];
            out.extend(parse_parts(&rest, line)?);
            out.push(Part::Lit(post.chars().collect()));
            return Ok(out);
        }
    }
    if bs.starts_with("link:") {
        let pieces = split_top(&b[5..], '|')?;
        if pieces.len() != 2 {
            return err("`{link: words | https://address}` needs the words and the address, split by `|`", line);
        }
        let words: Vec<char> = cs(&trim_one_space(&pieces[0])).trim_end().chars().collect();
        let url: Vec<char> = cs(&pieces[1]).trim().chars().collect();
        let mut out = vec![Part::Lit("[".chars().collect())];
        out.extend(parse_parts(&words, line)?);
        out.push(Part::Lit("](".chars().collect()));
        out.extend(parse_parts(&url, line)?);
        out.push(Part::Lit(")".chars().collect()));
        return Ok(out);
    }
    if bs.starts_with("once:") {
        let rest = trim_one_space(&b[5..]);
        return Ok(vec![Part::Variants { mode: VMode::Once, alts: vec![parse_parts(&rest, line)?, vec![]], site: new_site() }]);
    }
    if bs.starts_with("option ") {
        let head = split_top(&b[7..], ':')?;
        if head.len() >= 2 {
            let rest: Vec<char> = head[1..].iter().map(|h| cs(h)).collect::<Vec<_>>().join(":").chars().collect();
            let mut alts = Vec::new();
            for (k, x) in split_top(&rest, '|')?.iter().enumerate() {
                let x = if k == 0 { trim_one_space(x) } else { x.to_vec() };
                alts.push(parse_parts(&x, line)?);
            }
            if alts.len() < 2 {
                return err("`{option n: a|b|c}` needs at least two alternatives", line);
            }
            let mut branches = Vec::new();
            for i in 1..alts.len() {
                let cond: Vec<char> = format!("({}) == {}", cs(&head[0]), i).chars().collect();
                branches.push((parse_expr_str(&cond, line)?, alts[i - 1].clone()));
            }
            let otherwise = alts.last().cloned();
            return Ok(vec![Part::Cond { branches, otherwise }]);
        }
    }
    Ok(vec![interpolation_node(body, line)?])
}

fn interpolation_node(body: &[char], line: usize) -> R<Part> {
    let b: Vec<char> = cs(body).trim().chars().collect();
    let bs = cs(&b);
    if bs.starts_with("if ") {
        let pieces = split_top(&b, '|')?;
        let mut branches = vec![cond_part(&pieces[0], line, true)?];
        let mut otherwise = None;
        for (k, p) in pieces.iter().enumerate().skip(1) {
            if cs(p).starts_with("else if ") {
                branches.push(cond_part(p, line, false)?);
            } else if k == pieces.len() - 1 {
                otherwise = Some(parse_parts(p, line)?);
            } else {
                return err("in `{if ...}`, only the last alternative may be a plain text", line);
            }
        }
        return Ok(Part::Cond { branches, otherwise });
    }
    for (mode, vm) in [("cycle", VMode::Cycle), ("stick", VMode::Stick)] {
        let pre = format!("{}:", mode);
        if bs.starts_with(&pre) {
            let rest: Vec<char> = b[pre.chars().count()..].to_vec();
            let mut alts = Vec::new();
            for x in split_top(&rest, '|')? {
                alts.push(parse_parts(&x, line)?);
            }
            return Ok(Part::Variants { mode: vm, alts, site: new_site() });
        }
    }
    let pieces = split_top(&b, '|')?;
    if pieces.len() >= 2 {
        let mut alts = Vec::new();
        for x in &pieces {
            alts.push(parse_parts(x, line)?);
        }
        return Ok(Part::Variants { mode: VMode::Random, alts, site: new_site() });
    }
    Ok(Part::Interp(parse_expr_str(&b, line)?))
}

fn make_text(raw: &str, line: usize) -> R<Rc<Text>> {
    let chars: Vec<char> = raw.chars().collect();
    Ok(Rc::new(Text { parts: parse_parts(&chars, line)?, line }))
}

fn blk(v: Vec<Stmt>) -> Block {
    Rc::new(v)
}

// -------------------------------------------------------------- parser
pub struct Parser {
    t: Vec<Tok>,
    i: usize,
    pub filename: String,
}

type Args = Vec<(Option<String>, Expr)>;

impl Parser {
    pub fn new(t: Vec<Tok>) -> Self {
        Parser { t, i: 0, filename: String::new() }
    }
    fn peek(&self, k: usize) -> &Tok {
        &self.t[(self.i + k).min(self.t.len() - 1)]
    }
    fn kind(&self, k: usize) -> Kind {
        self.peek(k).kind
    }
    fn val(&self, k: usize) -> &str {
        &self.peek(k).val
    }
    fn line(&self) -> usize {
        self.peek(0).line
    }
    fn fail<T>(&self, msg: impl Into<String>) -> R<T> {
        err(msg, self.line())
    }
    fn next(&mut self) -> Tok {
        let t = self.peek(0).clone();
        self.i += 1;
        t
    }
    fn is_kw_at(&self, w: &str, k: usize) -> bool {
        self.kind(k) == Kind::Name && self.val(k) == w
    }
    fn is_kw(&self, w: &str) -> bool {
        self.is_kw_at(w, 0)
    }
    fn is_op_at(&self, o: &str, k: usize) -> bool {
        self.kind(k) == Kind::Op && self.val(k) == o
    }
    fn is_op(&self, o: &str) -> bool {
        self.is_op_at(o, 0)
    }
    pub fn describe(&self) -> String {
        let t = self.peek(0);
        match t.kind {
            Kind::Newline => "the end of the line".to_string(),
            Kind::Indent => "an indent".to_string(),
            Kind::Dedent => "the end of the block".to_string(),
            Kind::Eof => "the end of the file".to_string(),
            _ => format!("`{}`", t.val),
        }
    }
    fn expect_kw(&mut self, w: &str) -> R {
        if !self.is_kw(w) {
            return self.fail(format!("expected `{}` here, found {}", w, self.describe()));
        }
        self.next();
        Ok(())
    }
    fn expect_op(&mut self, o: &str) -> R {
        if !self.is_op(o) {
            return self.fail(format!("expected `{}` here, found {}", o, self.describe()));
        }
        self.next();
        Ok(())
    }
    fn expect_kind(&mut self, k: Kind) -> R<Tok> {
        if self.kind(0) != k {
            return self.fail(format!("expected {} here, found {}", k.word(), self.describe()));
        }
        Ok(self.next())
    }
    fn ident(&mut self) -> R<String> {
        if self.kind(0) != Kind::Name {
            return self.fail(format!("expected a name here, found {}", self.describe()));
        }
        let v = self.val(0).to_string();
        if is_reserved(&v) {
            return self.fail(format!("`{}` is a reserved word and cannot be used as a name", v));
        }
        self.next();
        Ok(v)
    }
    fn scene_ref(&mut self) -> R<String> {
        let mut name = self.ident()?;
        while self.is_op(".") {
            self.next();
            name.push('.');
            name.push_str(&self.ident()?);
        }
        Ok(name)
    }
    fn newline(&mut self) -> R {
        self.expect_kind(Kind::Newline).map(|_| ())
    }
    fn reserved_as_name(&self) -> R {
        if self.kind(0) == Kind::Name
            && is_reserved(self.val(0))
            && self.kind(1) == Kind::Op
            && ["=", "+=", "-=", "*=", "/=", ":", "."].contains(&self.val(1))
        {
            return self.fail(format!("`{}` is a reserved word and cannot be used as a name", self.val(0)));
        }
        Ok(())
    }
    fn int_tok(&mut self) -> R<i64> {
        let t = self.expect_kind(Kind::Int)?;
        t.val.parse::<i64>().or_else(|_| err("this number is too large", t.line))
    }

    // ---- file
    pub fn file(&mut self) -> R<Vec<Item>> {
        let mut items = Vec::new();
        while self.kind(0) != Kind::Eof {
            self.top_item(&mut items)?;
        }
        Ok(items)
    }

    fn top_item(&mut self, out: &mut Vec<Item>) -> R {
        self.reserved_as_name()?;
        let (k, v) = (self.kind(0), self.val(0).to_string());
        if k != Kind::Name {
            return self.fail(format!("unexpected {} at the top level", self.describe()));
        }
        match v.as_str() {
            "import" => out.push(self.import()?),
            "enum" => out.push(self.enum_()?),
            "grammar" => out.push(self.grammar()?),
            "entity" => out.push(self.entity()?),
            "trait" => out.push(self.trait_()?),
            "fn" => out.push(Item::Fn(Rc::new(self.fn_()?))),
            "scene" => out.push(Item::Scene(Rc::new(self.scene(false)?))),
            "sequence" => {
                for s in self.sequence()? {
                    out.push(Item::Scene(Rc::new(s)));
                }
            }
            "rule" => out.push(self.rule()?),
            "event" => out.push(self.event_decl()?),
            "relation" => out.push(self.relation()?),
            "record" => out.push(self.record()?),
            "modifier" => out.push(self.modifier()?),
            _ => {
                if is_reserved(&v) {
                    return self.fail(format!("`{}` cannot start a declaration here", v));
                }
                if self.kind(1) == Kind::Name && !is_reserved(self.val(1)) && self.kind(2) == Kind::Newline {
                    out.push(self.instance()?);
                } else {
                    out.push(self.var_decl()?);
                }
            }
        }
        Ok(())
    }

    fn import(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let mut parts = vec![self.ident()?];
        while self.is_op(".") {
            self.next();
            parts.push(self.ident()?);
        }
        let mut alias = None;
        if self.is_kw("as") {
            self.next();
            alias = Some(self.ident()?);
        }
        self.newline()?;
        Ok(Item::Import(ImportDecl { path: parts.join("."), alias, line }))
    }

    fn grammar(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        if self.kind(0) == Kind::Dedent {
            return self.fail("a grammar needs at least one rule, for example `start = \"...\"`".to_string());
        }
        let mut rules = vec![];
        while self.kind(0) != Kind::Dedent {
            let rline = self.line();
            let rname = self.ident()?;
            self.expect_op("=")?;
            let mut alts = vec![];
            let mut weights: Vec<Option<i64>> = vec![];
            loop {
                if self.kind(0) != Kind::Text {
                    return self.fail(format!("a grammar rule is quoted text, or several joined with `|`, found {}", self.describe()));
                }
                let t = self.next();
                alts.push(make_text(&t.val, t.line)?);
                if self.kind(0) == Kind::Percent {
                    let w = self.next();
                    weights.push(Some((w.val.parse::<f64>().unwrap() * 100.0 + 0.5).floor() as i64));
                } else {
                    weights.push(None);
                }
                if !self.is_op("|") {
                    break;
                }
                self.next();
            }
            self.newline()?;
            if weights.iter().all(|w| w.is_none()) {
                weights.clear();
            }
            rules.push(GrammarRule { name: rname, alts, line: rline, weights });
        }
        self.next();
        Ok(Item::Grammar(Rc::new(GrammarDecl { name, rules, line })))
    }

    fn enum_(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        self.expect_op("=")?;
        let mut values = vec![self.ident()?];
        while self.is_op("|") {
            self.next();
            values.push(self.ident()?);
        }
        self.newline()?;
        Ok(Item::Enum(EnumDecl { name, values, line }))
    }

    fn event_decl(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        let params = if self.is_op("(") { self.params()? } else { vec![] };
        self.newline()?;
        Ok(Item::Event(EventDecl { name, params, line }))
    }

    fn var_decl(&mut self) -> R<Item> {
        let line = self.line();
        let name = self.ident()?;
        let mut typ = None;
        if self.is_op(":") {
            self.next();
            typ = Some(self.type_()?);
        }
        self.expect_op("=")?;
        let value = self.expr()?;
        self.newline()?;
        Ok(Item::Var(VarDecl { name, typ, value, line }))
    }

    fn instance(&mut self) -> R<Item> {
        let line = self.line();
        let mut typ = self.ident()?;
        let mut name = self.ident()?;
        if typ == "player" {
            // `player Hero` declares the player character, always called `player`
            typ = name;
            name = "player".to_string();
        }
        self.newline()?;
        let mut values = Vec::new();
        if self.kind(0) == Kind::Indent {
            self.next();
            while self.kind(0) != Kind::Dedent {
                let f = self.ident()?;
                self.expect_op("=")?;
                values.push((f, self.expr()?));
                self.newline()?;
            }
            self.next();
        }
        Ok(Item::Instance(InstanceDecl { typ, name, values, line }))
    }

    fn record(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let mut fields = Vec::new();
        while self.kind(0) != Kind::Dedent {
            let f = self.ident()?;
            self.expect_op(":")?;
            let typ = self.type_()?;
            let mut val = None;
            if self.is_op("=") {
                self.next();
                val = Some(self.expr()?);
            }
            self.newline()?;
            fields.push(FieldDecl { name: f, typ: Some(typ), value: val });
        }
        self.next();
        Ok(Item::Record(RecordDecl { name, fields, line }))
    }

    fn relation(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        self.expect_op(":")?;
        let typ = self.type_()?;
        let mut val = None;
        if self.is_op("=") {
            self.next();
            val = Some(self.expr()?);
        }
        self.expect_kw("between")?;
        let a = self.ident()?;
        self.expect_kw("and")?;
        let b = self.ident()?;
        let mut symmetric = false;
        if self.is_kw("symmetric") {
            self.next();
            symmetric = true;
        }
        self.newline()?;
        Ok(Item::Relation(RelationDecl { name, typ, value: val, a, b, symmetric, line }))
    }

    fn entity(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        let (mut parent, mut traits) = (None, Vec::new());
        if self.is_kw("is") {
            self.next();
            parent = Some(self.ident()?);
        }
        if self.is_kw("has") {
            self.next();
            traits.push(self.ident()?);
            while self.is_op(",") {
                self.next();
                traits.push(self.ident()?);
            }
        }
        self.newline()?;
        let (mut fields, mut fns, mut triggers) = (Vec::new(), Vec::new(), Vec::new());
        if self.kind(0) == Kind::Indent {
            self.next();
            while self.kind(0) != Kind::Dedent {
                self.member(&mut fields, &mut fns, &mut triggers, false)?;
            }
            self.next();
        }
        Ok(Item::Entity(Rc::new(EntityDecl { name, parent, traits, fields, fns, triggers, line })))
    }

    fn trait_(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let (mut fields, mut fns, mut triggers) = (Vec::new(), Vec::new(), Vec::new());
        while self.kind(0) != Kind::Dedent {
            self.member(&mut fields, &mut fns, &mut triggers, true)?;
        }
        self.next();
        Ok(Item::Trait(Rc::new(TraitDecl { name, fields, fns, triggers, line })))
    }

    fn member(&mut self, fields: &mut Vec<FieldDecl>, fns: &mut Vec<Rc<FnDecl>>, triggers: &mut Vec<Rc<Trigger>>, allow_requires: bool) -> R {
        if self.is_kw("fn") {
            fns.push(Rc::new(self.fn_()?));
            return Ok(());
        }
        if self.is_kw("every") || self.is_kw("on") || self.is_kw("whenever") {
            triggers.push(Rc::new(self.trigger()?));
            return Ok(());
        }
        if self.is_kw("requires") {
            if !allow_requires {
                return self.fail("`requires` can only be used inside a trait");
            }
            self.next();
            if self.is_kw("fn") {
                self.next();
                self.ident()?;
                self.params()?;
                if self.is_op("->") {
                    self.next();
                    self.type_()?;
                }
            } else {
                self.ident()?;
                self.expect_op(":")?;
                self.type_()?;
            }
            return self.newline();
        }
        let name = self.ident()?;
        let (mut typ, mut val) = (None, None);
        if self.is_op(":") {
            self.next();
            typ = Some(self.type_()?);
        }
        if self.is_op("=") {
            self.next();
            val = Some(self.expr()?);
        }
        self.newline()?;
        fields.push(FieldDecl { name, typ, value: val });
        Ok(())
    }

    fn fn_(&mut self) -> R<FnDecl> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        let (params, defaults) = self.params_d()?;
        if self.is_op("->") {
            self.next();
            self.type_()?;
        }
        let body = self.block()?;
        Ok(FnDecl { name, params, defaults, body, line })
    }

    fn params(&mut self) -> R<Vec<String>> {
        Ok(self.params_d()?.0)
    }

    fn params_d(&mut self) -> R<(Vec<String>, Vec<(String, Expr)>)> {
        self.expect_op("(")?;
        let mut out: Vec<String> = Vec::new();
        let mut defaults: Vec<(String, Expr)> = Vec::new();
        while !self.is_op(")") {
            let pname = self.ident()?;
            out.push(pname.clone());
            if self.is_op(":") {
                self.next();
                self.type_()?;
            }
            if self.is_op("=") {
                self.next();
                let e = self.expr()?;
                defaults.push((pname, e));
            } else if !defaults.is_empty() {
                return self.fail(format!("`{}` has no default, but the parameter before it has one; put the parameters with defaults last", pname));
            }
            if self.is_op(",") {
                self.next();
            } else if !self.is_op(")") {
                return self.fail(format!("expected `,` or `)` here, found {}", self.describe()));
            }
        }
        self.next();
        Ok((out, defaults))
    }

    fn type_(&mut self) -> R<TypeRef> {
        if self.is_op("(") {
            self.next();
            self.type_()?;
            while self.is_op(",") {
                self.next();
                self.type_()?;
            }
            self.expect_op(")")?;
            return Ok(TypeRef { name: "tuple".into(), lo: None, hi: None });
        }
        if self.kind(0) != Kind::Name {
            return self.fail(format!("expected a type here, found {}", self.describe()));
        }
        let name = self.next().val;
        let mut t = TypeRef { name: name.clone(), lo: None, hi: None };
        match name.as_str() {
            "int" | "double" => {
                if self.is_op("[") {
                    self.next();
                    t.lo = Some(self.signed()?);
                    self.expect_op("..")?;
                    t.hi = Some(self.signed()?);
                    self.expect_op("]")?;
                }
            }
            "list" | "set" | "stack" | "queue" | "deque" | "pqueue" | "counter" | "grid" => {
                self.expect_op("[")?;
                self.type_()?;
                self.expect_op("]")?;
            }
            "map" => {
                self.expect_op("[")?;
                self.type_()?;
                self.expect_op(",")?;
                self.type_()?;
                self.expect_op("]")?;
            }
            n if is_reserved(n) => return self.fail(format!("`{}` is not a type", n)),
            _ => {}
        }
        Ok(t)
    }

    fn signed(&mut self) -> R<Num> {
        let mut neg = false;
        if self.is_op("-") {
            self.next();
            neg = true;
        }
        if self.kind(0) != Kind::Int && self.kind(0) != Kind::Double {
            return self.fail(format!("expected a number here, found {}", self.describe()));
        }
        let t = self.next();
        if t.kind == Kind::Int {
            let n: i64 = t.val.parse().or_else(|_| err("this number is too large", t.line))?;
            Ok(Num::I(if neg { -n } else { n }))
        } else {
            let n: f64 = t.val.parse().unwrap();
            Ok(Num::F(if neg { -n } else { n }))
        }
    }

    // ---- scenes and rules
    fn sequence(&mut self) -> R<Vec<SceneDecl>> {
        self.next();
        let name = self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let mut scenes = Vec::new();
        while self.kind(0) != Kind::Dedent {
            if !self.is_kw("scene") {
                return self.fail("only scenes can go inside a sequence");
            }
            let mut s = self.scene(true)?;
            s.sequence = Some(name.clone());
            scenes.push(s);
        }
        self.next();
        Ok(scenes)
    }

    fn signed_int(&mut self) -> R<i64> {
        let mut neg = false;
        if self.is_op("-") {
            self.next();
            neg = true;
        }
        let n = self.int_tok()?;
        Ok(if neg { -n } else { n })
    }

    fn line_opens_block(&self) -> bool {
        let mut k = 0;
        while self.kind(k) != Kind::Newline && self.kind(k) != Kind::Eof {
            k += 1;
        }
        self.kind(k + 1) == Kind::Indent
    }

    fn scene(&mut self, in_sequence: bool) -> R<SceneDecl> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        let (params, defaults) = if self.is_op("(") { self.params_d()? } else { (vec![], vec![]) };
        let (mut when, mut priority, mut once, mut takes): (Option<Expr>, i64, bool, Option<(i64, String)>) = (None, 0, false, None);
        let (mut whenever, mut on_event): (Option<Expr>, Option<String>) = (None, None);
        let (mut cooldown, mut chance, mut tags): (Option<Dur>, Option<f64>, Vec<String>) = (None, None, vec![]);
        let mut always = false;
        if self.is_kw("always") {
            self.next();
            always = true;
        } else if self.is_kw("once") {
            self.next();
            once = true;
        } else if self.is_kw("when") {
            self.next();
            when = Some(self.expr()?);
            if self.is_kw("once") {
                self.next();
                once = true;
            }
        }
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        loop {
            self.reserved_as_name()?;
            if self.is_kw("always") {
                self.next();
                always = true;
                self.newline()?;
            } else if self.is_kw("when") {
                self.next();
                when = Some(self.expr()?);
                self.newline()?;
            } else if self.is_kw("priority") {
                self.next();
                priority = self.signed_int()?;
                self.newline()?;
            } else if self.is_kw("once") {
                self.next();
                once = true;
                self.newline()?;
            } else if self.is_kw("takes") {
                let st = self.takes()?;
                if let Stmt::Takes { n, unit, .. } = st {
                    takes = Some((n, unit));
                }
            } else if self.is_kw("unless") && !self.line_opens_block() {
                self.next();
                let l = self.line();
                let neg = Expr::Not(Box::new(self.expr()?), l);
                when = Some(match when.take() {
                    None => neg,
                    Some(w) => Expr::And(Box::new(w), Box::new(neg)),
                });
                self.newline()?;
            } else if self.is_kw("cooldown") && self.kind(1) == Kind::Int {
                self.next();
                let n = self.int_tok()?;
                cooldown = Some(Dur { count: n, unit: self.ident()? });
                self.newline()?;
            } else if self.is_kw("chance") && self.kind(1) == Kind::Percent {
                self.next();
                chance = Some(self.next().val.parse::<f64>().unwrap() / 100.0);
                self.newline()?;
            } else if self.is_kw("tag") && self.kind(1) == Kind::Text {
                self.next();
                tags.push(self.next().val);
                while self.is_op(",") {
                    self.next();
                    tags.push(self.expect_kind(Kind::Text)?.val);
                }
                self.newline()?;
            } else if self.is_kw("whenever") {
                self.next();
                whenever = Some(self.expr()?);
                self.newline()?;
            } else if self.is_kw("on") && self.is_kw_at("event", 1) {
                self.next();
                self.next();
                on_event = Some(self.ident()?);
                self.newline()?;
            } else {
                break;
            }
        }
        if always && (when.is_some() || whenever.is_some() || on_event.is_some()) {
            return err(format!("scene `{}` says `always` but also has its own trigger. Use one or the other", name), line);
        }
        if !in_sequence && when.is_none() && whenever.is_none() && on_event.is_none() && (always || once) {
            when = Some(Expr::Bool(true));
        }
        if when.is_some() && (whenever.is_some() || on_event.is_some()) {
            return err(
                format!(
                    "scene `{}` has both `when` and a trigger. A scene is either picked by `when` or started by `whenever` / `on event`, not both",
                    name
                ),
                line,
            );
        }
        let mut body = Vec::new();
        while self.kind(0) != Kind::Dedent {
            body.push(self.stmt()?);
        }
        self.next();
        Ok(SceneDecl { name, params, defaults, when, priority, once, takes, body: blk(body), line, sequence: None, whenever, on_event, cooldown, chance, tags, file: self.filename.clone() })
    }

    fn modifier(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let (mut priority, mut clauses) = (0, Vec::new());
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("priority") {
                self.next();
                priority = self.signed_int()?;
                self.newline()?;
            } else if self.is_kw("while") {
                self.next();
                let cond = self.expr()?;
                let (mut var, mut it) = (None, None);
                if self.is_op(",") {
                    self.next();
                    self.expect_kw("for")?;
                    self.expect_kw("each")?;
                    var = Some(self.ident()?);
                    self.expect_kw("in")?;
                    it = Some(self.expr()?);
                }
                let body = self.block()?;
                let mut assigns = Vec::new();
                for st in body.iter() {
                    match st {
                        Stmt::Assign(a) => assigns.push(a.clone()),
                        _ => return err("inside a modifier only changes like `x += 2`, `x -= 10%` or `x = 5` are allowed", line),
                    }
                }
                clauses.push(ModClause { cond, var, it, body: assigns });
            } else {
                return self.fail(format!("a modifier needs `while ...`, found {}", self.describe()));
            }
        }
        self.next();
        Ok(Item::Modifier(Rc::new(ModifierDecl { name, priority, clauses, line })))
    }

    fn takes(&mut self) -> R<Stmt> {
        let line = self.line();
        self.next();
        let n = self.int_tok()?;
        let unit = self.ident()?;
        self.newline()?;
        Ok(Stmt::Takes { n, unit, line })
    }

    fn rule(&mut self) -> R<Item> {
        let line = self.line();
        self.next();
        let name = self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let (mut triggers, mut priority, mut cooldown): (Vec<Trigger>, i64, Option<Dur>) = (Vec::new(), 0, None);
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("priority") {
                self.next();
                priority = self.signed_int()?;
                self.newline()?;
            } else if self.is_kw("cooldown") && self.kind(1) == Kind::Int {
                self.next();
                let n = self.int_tok()?;
                cooldown = Some(Dur { count: n, unit: self.ident()? });
                self.newline()?;
            } else if self.is_kw("every") || self.is_kw("on") || self.is_kw("whenever") {
                triggers.push(self.trigger()?);
            } else {
                return self.fail(format!("a rule needs `every ...`, `on event ...` or `whenever ...`, found {}", self.describe()));
            }
        }
        self.next();
        let triggers = triggers
            .into_iter()
            .map(|mut t| {
                t.rule = name.clone();
                t.cooldown = cooldown.clone();
                Rc::new(t)
            })
            .collect();
        Ok(Item::Rule(Rc::new(RuleDecl { name, triggers, priority, line })))
    }

    fn trigger(&mut self) -> R<Trigger> {
        let line = self.line();
        let mut tr = Trigger {
            kind: TrigKind::Every,
            count: 1,
            unit: "tick".into(),
            event: String::new(),
            event_params: vec![],
            each_var: None,
            each_expr: None,
            cond: None,
            chance: None,
            cooldown: None,
            rule: String::new(),
            body: blk(vec![]),
            line,
        };
        if self.is_kw("every") {
            self.next();
            if self.kind(0) == Kind::Int {
                tr.count = self.int_tok()?;
            }
            tr.unit = self.ident()?;
            while self.is_op(",") {
                self.next();
                if self.is_kw("chance") && self.kind(1) == Kind::Percent {
                    self.next();
                    tr.chance = Some(self.next().val.parse::<f64>().unwrap() / 100.0);
                } else {
                    self.expect_kw("for")?;
                    self.expect_kw("each")?;
                    tr.each_var = Some(self.ident()?);
                    self.expect_kw("in")?;
                    tr.each_expr = Some(self.expr()?);
                }
            }
        } else if self.is_kw("whenever") {
            self.next();
            tr.kind = TrigKind::Whenever;
            tr.cond = Some(self.expr()?);
            if self.is_op(",") {
                self.next();
                self.expect_kw("for")?;
                self.expect_kw("each")?;
                tr.each_var = Some(self.ident()?);
                self.expect_kw("in")?;
                tr.each_expr = Some(self.expr()?);
            }
        } else {
            self.next();
            self.expect_kw("event")?;
            tr.kind = TrigKind::On;
            tr.event = self.ident()?;
            if self.is_op("(") {
                self.next();
                while !self.is_op(")") {
                    tr.event_params.push(self.ident()?);
                    if self.is_op(",") {
                        self.next();
                    }
                }
                self.next();
            }
        }
        tr.body = self.block()?;
        Ok(tr)
    }

    // ---- statements
    fn block(&mut self) -> R<Block> {
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let mut out = Vec::new();
        while self.kind(0) != Kind::Dedent {
            out.push(self.stmt()?);
        }
        self.next();
        Ok(blk(out))
    }

    fn args(&mut self) -> R<Args> {
        self.expect_op("(")?;
        let mut out = Vec::new();
        while !self.is_op(")") {
            let mut name = None;
            if self.kind(0) == Kind::Name && self.is_op_at("=", 1) {
                name = Some(self.next().val);
                self.next();
            }
            let mut e = self.expr()?;
            let line = self.line();
            if self.is_kw("where") || self.is_kw("by") {
                let (var, src) = match e {
                    Expr::Compare("in", l, r, _) => match *l {
                        Expr::Name(id, _) => (id, *r),
                        _ => return self.fail("a query reads like `n in Npc where n.mood < 20` or `n in Npc by n.mood`"),
                    },
                    _ => return self.fail("a query reads like `n in Npc where n.mood < 20` or `n in Npc by n.mood`"),
                };
                let (mut wher, mut by) = (None, None);
                if self.is_kw("where") {
                    self.next();
                    wher = Some(self.expr()?);
                }
                if self.is_kw("by") {
                    self.next();
                    by = Some(self.expr()?);
                }
                e = Expr::Query(Rc::new(QueryNode { var, src, wher, by, line }));
            } else if self.is_kw("for") {
                e = self.comp_tail(e, line)?;
            }
            out.push((name, e));
            if self.is_op(",") {
                self.next();
            } else if !self.is_op(")") {
                return self.fail(format!("expected `,` or `)` here, found {}", self.describe()));
            }
        }
        self.next();
        Ok(out)
    }

    fn duration(&mut self, node: &mut AssignNode) -> R {
        if self.is_kw("lasting") {
            self.next();
            let n = self.int_tok()?;
            node.lasting = Some(Dur { count: n, unit: self.ident()? });
        } else if self.is_kw("until") {
            self.next();
            node.until = Some(self.expr()?);
        }
        Ok(())
    }

    fn gain_tail(&mut self, subject: Option<Expr>, sign: i64, line: usize) -> R<Stmt> {
        if [Kind::Int, Kind::Double, Kind::Percent].contains(&self.kind(0)) {
            let amount = self.sum()?;
            let mut toward = None;
            if self.is_kw("toward") {
                self.next();
                if !matches!(amount, Expr::Pct(_)) {
                    return self.fail("`toward` goes with a percentage, for example `gains 20% toward 100`");
                }
                toward = Some(if self.kind(0) == Kind::Name && self.val(0) == "max" {
                    self.next();
                    Toward::Max
                } else if self.kind(0) == Kind::Name && self.val(0) == "min" {
                    self.next();
                    Toward::Min
                } else {
                    Toward::To(self.sum()?)
                });
            }
            let mut field = None;
            if self.kind(0) == Kind::Name && self.val(0) != "lasting" && self.val(0) != "until" && self.val(0) != "toward" {
                field = Some(self.ident()?);
            }
            let target = match (field, subject) {
                (Some(f), Some(s)) => Expr::Attr(Box::new(s), f, line),
                (Some(f), None) => Expr::Name(f, line),
                (None, Some(s)) => s,
                (None, None) => return self.fail("`gain` needs to say what you gain, for example `gain 10 gold`"),
            };
            let mut node = AssignNode {
                targets: vec![target],
                op: if sign > 0 { "+=".into() } else { "-=".into() },
                value: amount,
                line,
                lasting: None,
                until: None,
                gain: true,
                is_let: false,
                toward,
            };
            self.duration(&mut node)?;
            self.newline()?;
            return Ok(Stmt::Assign(Rc::new(node)));
        }
        let subject = match subject {
            Some(s) => s,
            None => return self.fail("`gain` and `lose` need an amount, for example `gain 10 gold`"),
        };
        let item = self.expr()?;
        self.newline()?;
        Ok(Stmt::GainItem { subject, item, sign, line })
    }

    fn stmt(&mut self) -> R<Stmt> {
        let (k, v, line) = {
            let t = self.peek(0);
            (t.kind, t.val.clone(), t.line)
        };
        if k == Kind::Text {
            self.next();
            self.newline()?;
            return Ok(Stmt::Narrate(make_text(&v, line)?));
        }
        if k != Kind::Name {
            return self.fail(format!("a statement cannot start with {}", self.describe()));
        }
        if v == "let" {
            self.next();
            let name = self.ident()?;
            if !self.is_op("=") {
                return self.fail(format!("`let {}` needs `=` and a value, for example `let {} = 0`", name, name));
            }
            self.next();
            let value = self.expr()?;
            self.newline()?;
            let node = AssignNode { targets: vec![Expr::Name(name, line)], op: "=".into(), value, line, lasting: None, until: None, gain: false, is_let: true, toward: None };
            return Ok(Stmt::Assign(Rc::new(node)));
        }
        self.reserved_as_name()?;
        match v.as_str() {
            "call" | "fire" => {
                self.next();
                let name = self.scene_ref()?;
                let args = if self.is_op("(") { self.args()? } else { vec![] };
                let mut after = None;
                let mut at = None;
                if v == "fire" && self.is_kw("after") {
                    self.next();
                    let n = self.int_tok()?;
                    after = Some(Dur { count: n, unit: self.ident()? });
                } else if v == "fire" && self.is_kw("at") {
                    self.next();
                    let unit = self.ident()?;
                    at = Some((unit, self.sum()?));
                }
                self.newline()?;
                return Ok(if v == "call" {
                    Stmt::CallScene { name, args, line }
                } else {
                    Stmt::Fire { name, args, line, after, at }
                });
            }
            "after" => {
                self.next();
                let count = self.int_tok()?;
                let unit = self.ident()?;
                return Ok(Stmt::After { count, unit, body: self.block()?, line });
            }
            "unless" => {
                self.next();
                let cond = Expr::Not(Box::new(self.expr()?), line);
                let body = self.block()?;
                let mut orelse = blk(vec![]);
                if self.is_kw("else") {
                    self.next();
                    orelse = self.block()?;
                }
                return Ok(Stmt::If { cond, body, orelse, line, unless: true });
            }
            "repeat" => {
                self.next();
                let count = self.expr()?;
                if self.is_kw("times") {
                    self.next();
                }
                return Ok(Stmt::Repeat { count, body: self.block()?, line });
            }
            "while" => {
                self.next();
                let cond = self.expr()?;
                return Ok(Stmt::While { cond, body: self.block()?, line });
            }
            "stop" | "skip" => {
                self.next();
                self.newline()?;
                return Ok(if v == "stop" { Stmt::Stop(line) } else { Stmt::Skip(line) });
            }
            "todo" => {
                self.next();
                let t = self.expect_kind(Kind::Text)?;
                self.newline()?;
                return Ok(Stmt::Todo(make_text(&t.val, t.line)?));
            }
            "gain" | "lose" => {
                self.next();
                return self.gain_tail(None, if v == "gain" { 1 } else { -1 }, line);
            }
            "return" => {
                self.next();
                let mut val = None;
                if self.kind(0) != Kind::Newline {
                    val = Some(self.expr()?);
                }
                self.newline()?;
                return Ok(Stmt::Return(val));
            }
            "continue" => {
                self.next();
                self.newline()?;
                return Ok(Stmt::Continue);
            }
            "image" if self.kind(1) == Kind::Text => {
                self.next();
                let file = self.next();
                let mut alt = String::new();
                if self.is_kw("alt") {
                    self.next();
                    alt = self.next().val.to_string();
                }
                self.newline()?;
                return Ok(Stmt::Narrate(make_text(&format!("![{}]({})", alt, file.val), file.line)?));
            }
            "pause" => {
                self.next();
                let (mut raw, mut pln) = ("Next".to_string(), line);
                if self.kind(0) == Kind::Text {
                    let t = self.next();
                    raw = t.val.to_string();
                    pln = t.line;
                }
                self.newline()?;
                let o = HubOption { text: make_text(&raw, pln)?, guard: None, body: blk(vec![]), hint: None, needs: None, once: false, greyed: false, label: None, fallback: false, each: None };
                return Ok(Stmt::Hub { options: vec![o], line, repeating: false, once_each: false });
            }
            "finish_game" => {
                self.next();
                let mut txt = None;
                if self.kind(0) == Kind::Text {
                    let t = self.next();
                    txt = Some(make_text(&t.val, t.line)?);
                }
                self.newline()?;
                return Ok(Stmt::Finish(txt));
            }
            "force" => {
                self.next();
                self.expect_kw("next")?;
                let name = self.scene_ref()?;
                let args = if self.is_op("(") { self.args()? } else { vec![] };
                self.newline()?;
                return Ok(Stmt::Force { name, args, line });
            }
            "takes" => return self.takes(),
            "first_time" => {
                self.next();
                let body = self.block()?;
                let mut orelse = blk(vec![]);
                if self.is_kw("else") {
                    self.next();
                    orelse = self.block()?;
                }
                return Ok(Stmt::FirstTime { body, orelse, site: new_site() });
            }
            "if" => return self.if_(),
            "for" => {
                self.next();
                self.expect_kw("each")?;
                let mut names = vec![self.ident()?];
                while self.is_op(",") {
                    self.next();
                    names.push(self.ident()?);
                }
                self.expect_kw("in")?;
                let iter = self.expr()?;
                let mut wher = None;
                if self.is_kw("where") {
                    self.next();
                    wher = Some(self.expr()?);
                }
                return Ok(Stmt::ForEach { names, iter, body: self.block()?, line, wher });
            }
            "match" => return self.match_(),
            "hub" | "choice" => return self.hub(),
            _ => {}
        }
        if is_reserved(&v) {
            return self.fail(format!("`{}` cannot start a statement here", v));
        }
        let first = self.postfix()?;
        if self.kind(0) == Kind::Name && (self.val(0) == "gains" || self.val(0) == "loses") {
            let sign = if self.val(0) == "gains" { 1 } else { -1 };
            self.next();
            return self.gain_tail(Some(first), sign, line);
        }
        let mut targets = vec![first];
        while self.is_op(",") {
            self.next();
            targets.push(self.postfix()?);
        }
        if self.kind(0) == Kind::Op && ["=", "+=", "-=", "*=", "/="].contains(&self.val(0)) {
            let op = self.next().val;
            if targets.len() > 1 && op != "=" {
                return self.fail("setting several names at once only works with `=`, for example `a, b = (1, 2)`");
            }
            let value = self.expr()?;
            let mut node = AssignNode { targets, op, value, line, lasting: None, until: None, gain: false, is_let: false, toward: None };
            self.duration(&mut node)?;
            if (node.lasting.is_some() || node.until.is_some()) && node.targets.len() > 1 {
                return self.fail("a temporary change (`lasting`, `until`) works on one variable at a time");
            }
            self.newline()?;
            return Ok(Stmt::Assign(Rc::new(node)));
        }
        if targets.len() == 1 && matches!(targets[0], Expr::Call(..)) {
            self.newline()?;
            return Ok(Stmt::ExprStmt(targets.pop().unwrap()));
        }
        self.fail("this line is not a statement. Did you mean to assign a value with `=`?")
    }

    fn if_(&mut self) -> R<Stmt> {
        let line = self.line();
        self.next();
        let cond = self.expr()?;
        let body = self.block()?;
        let mut orelse = blk(vec![]);
        if self.is_kw("else") {
            self.next();
            if self.is_kw("if") {
                orelse = blk(vec![self.if_()?]);
            } else {
                orelse = self.block()?;
            }
        }
        Ok(Stmt::If { cond, body, orelse, line, unless: false })
    }

    fn match_(&mut self) -> R<Stmt> {
        self.next();
        let subject = self.expr()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let (mut arms, mut orelse) = (Vec::new(), blk(vec![]));
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("else") {
                self.next();
                orelse = self.block()?;
            } else {
                let mut exprs = vec![self.expr()?];
                while self.is_op(",") {
                    self.next();
                    exprs.push(self.expr()?);
                }
                arms.push((exprs, self.block()?));
            }
        }
        self.next();
        Ok(Stmt::Match { subject, arms, orelse })
    }

    fn hub(&mut self) -> R<Stmt> {
        let line = self.line();
        let word = self.val(0).to_string();
        self.next();
        let mut once_each = false;
        if self.is_kw("once") {
            self.next();
            self.expect_kw("each")?;
            once_each = true;
        }
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        if self.kind(0) == Kind::Dedent {
            return self.fail(format!("a {} needs at least one option", word));
        }
        let mut options: Vec<HubOption> = Vec::new();
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("else") {
                let eline = self.line();
                self.next();
                self.newline()?;
                self.expect_kind(Kind::Indent)?;
                let mut body = Vec::new();
                while self.kind(0) != Kind::Dedent {
                    body.push(self.stmt()?);
                }
                self.next();
                if self.kind(0) != Kind::Dedent {
                    return self.fail("`else` must be the last option");
                }
                if options.is_empty() {
                    return self.fail(format!("`else` needs at least one option above it in the {}", word));
                }
                options.push(HubOption { text: make_text("", eline)?, guard: None, body: blk(body), hint: None, needs: None, once: false, greyed: false, label: None, fallback: true, each: None });
                break;
            }
            if self.is_kw("for") {
                self.next();
                self.expect_kw("each")?;
                let mut names = vec![self.ident()?];
                while self.is_op(",") {
                    self.next();
                    names.push(self.ident()?);
                }
                self.expect_kw("in")?;
                let iter = self.expr()?;
                let mut wher = None;
                if self.is_kw("where") {
                    self.next();
                    wher = Some(self.expr()?);
                }
                self.newline()?;
                self.expect_kind(Kind::Indent)?;
                if self.kind(0) == Kind::Dedent {
                    return self.fail("`for each` in a hub needs at least one option under it");
                }
                let each = Rc::new(HubEach { names, iter, wher });
                while self.kind(0) != Kind::Dedent {
                    let mut o = self.hub_option()?;
                    o.each = Some(each.clone());
                    options.push(o);
                }
                self.next();
            } else {
                options.push(self.hub_option()?);
            }
        }
        self.next();
        Ok(Stmt::Hub { options, line, repeating: word == "hub", once_each })
    }

    fn hub_option(&mut self) -> R<HubOption> {
        if self.kind(0) != Kind::Text {
            return self.fail(format!("a hub option starts with quoted text or `for each`, found {}", self.describe()));
        }
        let t = self.next();
        let mut label = None;
        if self.is_kw("as") {
            self.next();
            label = Some(self.ident()?);
        }
        let mut guard = None;
        if self.is_kw("if") {
            self.next();
            guard = Some(self.expr()?);
        } else if self.is_kw("unless") {
            self.next();
            guard = Some(Expr::Not(Box::new(self.expr()?), t.line));
        }
        let mut needs = None;
        if self.is_kw("needs") {
            self.next();
            needs = Some(self.expr()?);
        }
        let mut once = false;
        let mut greyed = false;
        if self.is_kw("once") {
            self.next();
            once = true;
            if self.is_kw("greyed") {
                self.next();
                greyed = true;
            }
        }
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        let mut hint = None;
        if self.is_kw("hint") && self.kind(1) == Kind::Text {
            self.next();
            let h = self.next();
            hint = Some(make_text(&h.val, h.line)?);
            self.newline()?;
        }
        let mut body = Vec::new();
        while self.kind(0) != Kind::Dedent {
            body.push(self.stmt()?);
        }
        self.next();
        Ok(HubOption { text: make_text(&t.val, t.line)?, guard, body: blk(body), hint, needs, once, greyed, label, fallback: false, each: None })
    }

    // ---- expressions
    pub fn expr(&mut self) -> R<Expr> {
        let mut e = self.or_()?;
        while self.is_op("??") {
            self.next();
            e = Expr::Coalesce(Box::new(e), Box::new(self.or_()?));
        }
        if self.is_kw("if") {
            self.next();
            let cond = self.or_()?;
            self.expect_kw("else")?;
            return Ok(Expr::Ternary(Box::new(cond), Box::new(e), Box::new(self.expr()?)));
        }
        Ok(e)
    }

    fn or_(&mut self) -> R<Expr> {
        let mut e = self.and_()?;
        while self.is_kw("or") {
            self.next();
            e = Expr::Or(Box::new(e), Box::new(self.and_()?));
        }
        Ok(e)
    }

    fn and_(&mut self) -> R<Expr> {
        let mut e = self.not_()?;
        while self.is_kw("and") {
            self.next();
            e = Expr::And(Box::new(e), Box::new(self.not_()?));
        }
        Ok(e)
    }

    fn not_(&mut self) -> R<Expr> {
        if self.is_kw("not") {
            let line = self.line();
            self.next();
            return Ok(Expr::Not(Box::new(self.not_()?), line));
        }
        self.comparison()
    }

    fn rng(&mut self) -> R<Expr> {
        let e = self.sum()?;
        if self.is_op("..") {
            let line = self.line();
            self.next();
            return Ok(Expr::Range(Box::new(e), Box::new(self.sum()?), line));
        }
        Ok(e)
    }

    fn comparison(&mut self) -> R<Expr> {
        let mut e = self.rng()?;
        let line = self.line();
        if self.kind(0) == Kind::Op && ["==", "!=", "<", "<=", ">", ">="].contains(&self.val(0)) {
            let op: &'static str = match self.next().val.as_str() {
                "==" => "==",
                "!=" => "!=",
                "<" => "<",
                "<=" => "<=",
                ">" => ">",
                _ => ">=",
            };
            e = Expr::Compare(op, Box::new(e), Box::new(self.rng()?), line);
        } else if self.is_kw("in") {
            self.next();
            e = Expr::Compare("in", Box::new(e), Box::new(self.rng()?), line);
        } else if self.is_kw("not") && self.is_kw_at("in", 1) {
            self.next();
            self.next();
            e = Expr::Compare("not in", Box::new(e), Box::new(self.rng()?), line);
        }
        if self.kind(0) == Kind::Op && ["==", "!=", "<", "<=", ">", ">="].contains(&self.val(0)) {
            return self.fail("comparisons cannot be chained; use `and` (for example `1 < x and x < 5`)");
        }
        Ok(e)
    }

    fn sum(&mut self) -> R<Expr> {
        let mut e = self.term()?;
        while self.kind(0) == Kind::Op && (self.val(0) == "+" || self.val(0) == "-") {
            let line = self.line();
            let op = self.next().val.chars().next().unwrap();
            e = Expr::Bin(op, Box::new(e), Box::new(self.term()?), line);
        }
        Ok(e)
    }

    fn term(&mut self) -> R<Expr> {
        let mut e = self.unary()?;
        while self.kind(0) == Kind::Op && (self.val(0) == "*" || self.val(0) == "/" || self.val(0) == "%") {
            let line = self.line();
            let op = self.next().val.chars().next().unwrap();
            e = Expr::Bin(op, Box::new(e), Box::new(self.unary()?), line);
        }
        Ok(e)
    }

    fn unary(&mut self) -> R<Expr> {
        if self.is_op("-") {
            let line = self.line();
            self.next();
            return Ok(Expr::Neg(Box::new(self.unary()?), line));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            let line = self.line();
            if self.is_op(".") {
                self.next();
                let n = self.ident()?;
                e = Expr::Attr(Box::new(e), n, line);
            } else if self.is_op("[") {
                self.next();
                if self.is_op(":") {
                    self.next();
                    let hi = if self.is_op("]") { None } else { Some(Box::new(self.expr()?)) };
                    self.expect_op("]")?;
                    e = Expr::Slice(Box::new(e), None, hi, line);
                } else {
                    let first = self.expr()?;
                    if self.is_op(":") {
                        self.next();
                        let hi = if self.is_op("]") { None } else { Some(Box::new(self.expr()?)) };
                        self.expect_op("]")?;
                        e = Expr::Slice(Box::new(e), Some(Box::new(first)), hi, line);
                    } else {
                        let mut args = vec![first];
                        while self.is_op(",") {
                            self.next();
                            args.push(self.expr()?);
                        }
                        self.expect_op("]")?;
                        e = Expr::Index(Box::new(e), args, line);
                    }
                }
            } else if self.is_op("(") {
                let a = self.args()?;
                e = Expr::Call(Box::new(e), a, line);
            } else {
                return Ok(e);
            }
        }
    }

    fn comp_tail(&mut self, expr: Expr, line: usize) -> R<Expr> {
        self.expect_kw("for")?;
        let var = self.ident()?;
        self.expect_kw("in")?;
        let src = self.or_()?;
        let mut wher = None;
        if self.is_kw("where") {
            self.next();
            wher = Some(self.expr()?);
        }
        Ok(Expr::ListComp(Rc::new(CompNode { expr, var, src, wher, line })))
    }

    fn primary(&mut self) -> R<Expr> {
        let (k, v, line) = {
            let t = self.peek(0);
            (t.kind, t.val.clone(), t.line)
        };
        match k {
            Kind::Int => {
                self.next();
                return Ok(Expr::Num(Num::I(v.parse().or_else(|_| err("this number is too large", line))?)));
            }
            Kind::Double => {
                self.next();
                return Ok(Expr::Num(Num::F(v.parse().unwrap())));
            }
            Kind::Percent => {
                self.next();
                let num: f64 = v.parse().unwrap();
                if self.is_kw("of") {
                    self.next();
                    return Ok(Expr::PctOf(num, Box::new(self.postfix()?), line));
                }
                return Ok(Expr::Pct(num));
            }
            Kind::Text => {
                self.next();
                return Ok(Expr::Text(make_text(&v, line)?));
            }
            Kind::Name if v == "true" || v == "false" => {
                self.next();
                return Ok(Expr::Bool(v == "true"));
            }
            Kind::Name => return Ok(Expr::Name(self.ident()?, line)),
            _ => {}
        }
        if self.is_op("(") {
            self.next();
            if self.is_op(")") {
                self.next();
                return Ok(Expr::Tuple(vec![]));
            }
            let e = self.expr()?;
            if self.is_op(",") {
                let mut items = vec![e];
                while self.is_op(",") {
                    self.next();
                    if self.is_op(")") {
                        break;
                    }
                    items.push(self.expr()?);
                }
                self.expect_op(")")?;
                return Ok(Expr::Tuple(items));
            }
            self.expect_op(")")?;
            return Ok(e);
        }
        if self.is_op("[") {
            self.next();
            let mut items = Vec::new();
            while !self.is_op("]") {
                items.push(self.expr()?);
                if items.len() == 1 && self.is_kw("for") {
                    let l = self.line();
                    let comp = self.comp_tail(items.pop().unwrap(), l)?;
                    self.expect_op("]")?;
                    return Ok(comp);
                }
                if self.is_op(",") {
                    self.next();
                } else if !self.is_op("]") {
                    return self.fail(format!("expected `,` or `]` here, found {}", self.describe()));
                }
            }
            self.next();
            return Ok(Expr::List(items));
        }
        if self.is_op("{") {
            self.next();
            if self.is_op("}") {
                self.next();
                return Ok(Expr::Map(vec![]));
            }
            let first = self.expr()?;
            if self.is_op(":") {
                let mut pairs = Vec::new();
                self.next();
                pairs.push((first, self.expr()?));
                while self.is_op(",") {
                    self.next();
                    if self.is_op("}") {
                        break;
                    }
                    let key = self.expr()?;
                    if !self.is_op(":") {
                        return self.fail("a map needs `key: value` for every item; a set has only values");
                    }
                    self.next();
                    pairs.push((key, self.expr()?));
                }
                self.expect_op("}")?;
                return Ok(Expr::Map(pairs));
            }
            let mut items = vec![first];
            while self.is_op(",") {
                self.next();
                if self.is_op("}") {
                    break;
                }
                items.push(self.expr()?);
            }
            self.expect_op("}")?;
            return Ok(Expr::Set(items));
        }
        self.fail(format!("expected a value here, found {}", self.describe()))
    }
}

pub fn parse_source(src: &str) -> R<Vec<Item>> {
    parse_source_file(src, "")
}

pub fn parse_source_file(src: &str, filename: &str) -> R<Vec<Item>> {
    let toks = tokenize(src)?;
    let mut p = Parser::new(toks);
    p.filename = filename.to_string();
    p.file()
}
