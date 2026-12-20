//! A checking parser: accepts exactly the syntax in GRAMMAR.md and reports the first error. Builds no tree yet.
//! Port of `tools/check_grammar.py`; keep the two in step (the `rust` test suite compares them).
use crate::lexer::{lex_line, scan_string, Kind, Tok};
use crate::{is_reserved, LeyError, R};

pub struct Parser {
    t: Vec<Tok>,
    i: usize,
}

fn err<T>(msg: impl Into<String>, line: usize) -> R<T> {
    Err(LeyError::new(msg, line))
}

impl Parser {
    pub fn new(t: Vec<Tok>) -> Self {
        Parser { t, i: 0 }
    }

    // ---- helpers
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
    fn describe(&self) -> String {
        let t = self.peek(0);
        match t.kind {
            Kind::Newline => "the end of the line".to_string(),
            Kind::Indent => "an indent".to_string(),
            Kind::Dedent => "the end of the block".to_string(),
            Kind::Eof => "the end of the file".to_string(),
            _ => format!("`{}`", t.val),
        }
    }
    fn ident(&mut self) -> R {
        if self.kind(0) != Kind::Name {
            return self.fail(format!("expected a name here, found {}", self.describe()));
        }
        let v = self.val(0).to_string();
        if is_reserved(&v) {
            return self.fail(format!("`{}` is a reserved word and cannot be used as a name", v));
        }
        self.next();
        Ok(())
    }
    fn scene_ref(&mut self) -> R {
        self.ident()?;
        while self.is_op(".") {
            self.next();
            self.ident()?;
        }
        Ok(())
    }
    fn newline(&mut self) -> R {
        self.expect_kind(Kind::Newline).map(|_| ())
    }
    fn check_not_used_as_name(&self) -> R {
        if self.kind(0) == Kind::Name
            && is_reserved(self.val(0))
            && self.kind(1) == Kind::Op
            && ["=", "+=", "-=", "*=", "/=", ":", "."].contains(&self.val(1))
        {
            return self.fail(format!("`{}` is a reserved word and cannot be used as a name", self.val(0)));
        }
        Ok(())
    }

    // ---- top level
    pub fn file(&mut self) -> R {
        while self.kind(0) != Kind::Eof {
            self.top_item()?;
        }
        Ok(())
    }

    fn top_item(&mut self) -> R {
        let (k, v) = (self.kind(0), self.val(0).to_string());
        if k != Kind::Name {
            return self.fail(format!("unexpected {} at the top level", self.describe()));
        }
        self.check_not_used_as_name()?;
        match v.as_str() {
            "import" => return self.import(),
            "enum" => return self.enum_(),
            "grammar" => return self.grammar(),
            "entity" => return self.entity(),
            "trait" => return self.trait_(),
            "fn" => return self.fn_(),
            "scene" => return self.scene(),
            "sequence" => return self.sequence(),
            "rule" => return self.rule(),
            "event" => return self.event_decl(),
            "relation" => return self.relation(),
            "record" => return self.record(),
            "modifier" => return self.modifier(),
            _ => {}
        }
        if is_reserved(&v) {
            return self.fail(format!("`{}` cannot start a declaration here", v));
        }
        if self.kind(1) == Kind::Name && !is_reserved(self.val(1)) && self.kind(2) == Kind::Newline {
            return self.instance();
        }
        self.var_decl()
    }

    fn import(&mut self) -> R {
        self.next();
        self.ident()?;
        while self.is_op(".") {
            self.next();
            self.ident()?;
        }
        if self.is_kw("as") {
            self.next();
            self.ident()?;
        }
        self.newline()
    }

    fn enum_(&mut self) -> R {
        self.next();
        self.ident()?;
        self.expect_op("=")?;
        self.ident()?;
        while self.is_op("|") {
            self.next();
            self.ident()?;
        }
        self.newline()
    }

    fn grammar(&mut self) -> R {
        self.next();
        self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        if self.kind(0) == Kind::Dedent {
            return self.fail("a grammar needs at least one rule, for example `start = \"...\"`".to_string());
        }
        while self.kind(0) != Kind::Dedent {
            self.ident()?;
            self.expect_op("=")?;
            loop {
                if self.kind(0) != Kind::Text {
                    return self.fail(format!("a grammar rule is quoted text, or several joined with `|`, found {}", self.describe()));
                }
                let v = self.val(0).to_string();
                self.text(&v)?;
                self.next();
                if self.kind(0) == Kind::Percent {
                    self.next();
                }
                if !self.is_op("|") {
                    break;
                }
                self.next();
            }
            self.newline()?;
        }
        self.next();
        Ok(())
    }

    fn event_decl(&mut self) -> R {
        self.next();
        self.ident()?;
        if self.is_op("(") {
            self.params()?;
        }
        self.newline()
    }

    fn record(&mut self) -> R {
        self.next();
        self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        while self.kind(0) != Kind::Dedent {
            self.ident()?;
            self.expect_op(":")?;
            self.type_()?;
            if self.is_op("=") {
                self.next();
                self.expr()?;
            }
            self.newline()?;
        }
        self.next();
        Ok(())
    }

    fn relation(&mut self) -> R {
        self.next();
        self.ident()?;
        self.expect_op(":")?;
        self.type_()?;
        if self.is_op("=") {
            self.next();
            self.expr()?;
        }
        self.expect_kw("between")?;
        self.ident()?;
        self.expect_kw("and")?;
        self.ident()?;
        if self.is_kw("symmetric") {
            self.next();
        }
        self.newline()
    }

    fn var_decl(&mut self) -> R {
        self.ident()?;
        if self.is_op(":") {
            self.next();
            self.type_()?;
        }
        self.expect_op("=")?;
        self.expr()?;
        self.newline()
    }

    fn instance(&mut self) -> R {
        self.ident()?;
        self.ident()?;
        self.newline()?;
        if self.kind(0) == Kind::Indent {
            self.next();
            while self.kind(0) != Kind::Dedent {
                self.ident()?;
                self.expect_op("=")?;
                self.expr()?;
                self.newline()?;
            }
            self.next();
        }
        Ok(())
    }

    fn entity(&mut self) -> R {
        self.next();
        self.ident()?;
        if self.is_kw("is") {
            self.next();
            self.ident()?;
        }
        if self.is_kw("has") {
            self.next();
            self.ident()?;
            while self.is_op(",") {
                self.next();
                self.ident()?;
            }
        }
        self.newline()?;
        if self.kind(0) == Kind::Indent {
            self.next();
            while self.kind(0) != Kind::Dedent {
                self.member(false)?;
            }
            self.next();
        }
        Ok(())
    }

    fn trait_(&mut self) -> R {
        self.next();
        self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        while self.kind(0) != Kind::Dedent {
            self.member(true)?;
        }
        self.next();
        Ok(())
    }

    fn member(&mut self, allow_requires: bool) -> R {
        if self.is_kw("fn") {
            return self.fn_();
        }
        if self.is_kw("every") || self.is_kw("on") {
            return self.trigger();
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
        self.ident()?;
        if self.is_op(":") {
            self.next();
            self.type_()?;
        }
        if self.is_op("=") {
            self.next();
            self.expr()?;
        }
        self.newline()
    }

    fn fn_(&mut self) -> R {
        self.next();
        self.ident()?;
        self.params()?;
        if self.is_op("->") {
            self.next();
            self.type_()?;
        }
        self.block()
    }

    fn params(&mut self) -> R {
        self.expect_op("(")?;
        let mut seen_default = false;
        while !self.is_op(")") {
            let pname = self.val(0).to_string();
            self.ident()?;
            if self.is_op(":") {
                self.next();
                self.type_()?;
            }
            if self.is_op("=") {
                self.next();
                self.expr()?;
                seen_default = true;
            } else if seen_default {
                return self.fail(format!("`{}` has no default, but the parameter before it has one; put the parameters with defaults last", pname));
            }
            if self.is_op(",") {
                self.next();
            } else if !self.is_op(")") {
                return self.fail(format!("expected `,` or `)` here, found {}", self.describe()));
            }
        }
        self.next();
        Ok(())
    }

    fn type_(&mut self) -> R {
        if self.is_op("(") {
            self.next();
            self.type_()?;
            while self.is_op(",") {
                self.next();
                self.type_()?;
            }
            return self.expect_op(")");
        }
        if self.kind(0) != Kind::Name {
            return self.fail(format!("expected a type here, found {}", self.describe()));
        }
        let name = self.next().val;
        match name.as_str() {
            "int" | "double" => {
                if self.is_op("[") {
                    self.next();
                    self.signed()?;
                    self.expect_op("..")?;
                    self.signed()?;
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
        Ok(())
    }

    fn signed(&mut self) -> R {
        if self.is_op("-") {
            self.next();
        }
        if self.kind(0) != Kind::Int && self.kind(0) != Kind::Double {
            return self.fail(format!("expected a number here, found {}", self.describe()));
        }
        self.next();
        Ok(())
    }

    // ---- scenes and rules
    fn sequence(&mut self) -> R {
        self.next();
        self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        while self.kind(0) != Kind::Dedent {
            if !self.is_kw("scene") {
                return self.fail("only scenes can go inside a sequence");
            }
            self.scene()?;
        }
        self.next();
        Ok(())
    }

    fn line_opens_block(&self) -> bool {
        let mut k = 0;
        while self.kind(k) != Kind::Newline && self.kind(k) != Kind::Eof {
            k += 1;
        }
        self.kind(k + 1) == Kind::Indent
    }

    fn scene(&mut self) -> R {
        self.next();
        self.ident()?;
        if self.is_op("(") {
            self.params()?;
        }
        if self.is_kw("always") || self.is_kw("once") {
            self.next();
        } else if self.is_kw("when") {
            self.next();
            self.expr()?;
            if self.is_kw("once") {
                self.next();
            }
        }
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        loop {
            self.check_not_used_as_name()?;
            if self.is_kw("always") {
                self.next();
                self.newline()?;
            } else if self.is_kw("when") {
                self.next();
                self.expr()?;
                self.newline()?;
            } else if self.is_kw("priority") {
                self.next();
                if self.is_op("-") {
                    self.next();
                }
                self.expect_kind(Kind::Int)?;
                self.newline()?;
            } else if self.is_kw("once") {
                self.next();
                self.newline()?;
            } else if self.is_kw("unless") && !self.line_opens_block() {
                self.next();
                self.expr()?;
                self.newline()?;
            } else if self.is_kw("cooldown") && self.kind(1) == Kind::Int {
                self.next();
                self.next();
                self.ident()?;
                self.newline()?;
            } else if self.is_kw("takes") && self.kind(1) == Kind::Int {
                self.next();
                self.next();
                self.ident()?;
                self.newline()?;
            } else if self.is_kw("chance") && self.kind(1) == Kind::Percent {
                self.next();
                self.next();
                self.newline()?;
            } else if self.is_kw("tag") && self.kind(1) == Kind::Text {
                self.next();
                self.next();
                while self.is_op(",") {
                    self.next();
                    self.expect_kind(Kind::Text)?;
                }
                self.newline()?;
            } else if self.is_kw("whenever") {
                self.next();
                self.expr()?;
                self.newline()?;
            } else if self.is_kw("on") && self.is_kw_at("event", 1) {
                self.next();
                self.next();
                self.ident()?;
                self.newline()?;
            } else {
                break;
            }
        }
        while self.kind(0) != Kind::Dedent {
            self.stmt()?;
        }
        self.next();
        Ok(())
    }

    fn modifier(&mut self) -> R {
        self.next();
        self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("priority") {
                self.next();
                if self.is_op("-") {
                    self.next();
                }
                self.expect_kind(Kind::Int)?;
                self.newline()?;
            } else if self.is_kw("while") {
                self.next();
                self.expr()?;
                self.each_clause()?;
                self.block()?;
            } else {
                return self.fail(format!("a modifier needs `while ...`, found {}", self.describe()));
            }
        }
        self.next();
        Ok(())
    }

    fn each_clause(&mut self) -> R {
        if self.is_op(",") {
            self.next();
            self.expect_kw("for")?;
            self.expect_kw("each")?;
            self.ident()?;
            self.expect_kw("in")?;
            self.expr()?;
        }
        Ok(())
    }

    fn rule(&mut self) -> R {
        self.next();
        self.ident()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("priority") {
                self.next();
                if self.is_op("-") {
                    self.next();
                }
                self.expect_kind(Kind::Int)?;
                self.newline()?;
            } else if self.is_kw("cooldown") && self.kind(1) == Kind::Int {
                self.next();
                self.next();
                self.ident()?;
                self.newline()?;
            } else if self.is_kw("every") || self.is_kw("on") || self.is_kw("whenever") {
                self.trigger()?;
            } else {
                return self.fail(format!(
                    "a rule needs `every ...`, `on event ...` or `whenever ...`, found {}",
                    self.describe()
                ));
            }
        }
        self.next();
        Ok(())
    }

    fn trigger(&mut self) -> R {
        if self.is_kw("every") {
            self.next();
            if self.kind(0) == Kind::Int {
                self.next();
            }
            self.ident()?;
            while self.is_op(",") {
                self.next();
                if self.is_kw("chance") && self.kind(1) == Kind::Percent {
                    self.next();
                    self.next();
                    continue;
                }
                self.expect_kw("for")?;
                self.expect_kw("each")?;
                self.ident()?;
                self.expect_kw("in")?;
                self.expr()?;
            }
        } else if self.is_kw("whenever") {
            self.next();
            self.expr()?;
            self.each_clause()?;
        } else {
            self.next();
            self.expect_kw("event")?;
            self.ident()?;
            if self.is_op("(") {
                self.next();
                while !self.is_op(")") {
                    self.ident()?;
                    if self.is_op(",") {
                        self.next();
                    }
                }
                self.next();
            }
        }
        self.block()
    }

    // ---- statements
    fn block(&mut self) -> R {
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        while self.kind(0) != Kind::Dedent {
            self.stmt()?;
        }
        self.next();
        Ok(())
    }

    fn stmt(&mut self) -> R {
        let (k, v) = (self.kind(0), self.val(0).to_string());
        if k == Kind::Text {
            self.text(&v)?;
            self.next();
            return self.newline();
        }
        if k != Kind::Name {
            return self.fail(format!("a statement cannot start with {}", self.describe()));
        }
        if v == "let" {
            self.next();
            self.ident()?;
            self.expect_op("=")?;
            self.expr()?;
            return self.newline();
        }
        self.check_not_used_as_name()?;
        match v.as_str() {
            "call" | "fire" => {
                self.next();
                self.scene_ref()?;
                if self.is_op("(") {
                    self.args()?;
                }
                if v == "fire" && self.is_kw("after") {
                    self.next();
                    self.expect_kind(Kind::Int)?;
                    self.ident()?;
                } else if v == "fire" && self.is_kw("at") {
                    self.next();
                    self.ident()?;
                    self.sum()?;
                }
                return self.newline();
            }
            "after" => {
                self.next();
                self.expect_kind(Kind::Int)?;
                self.ident()?;
                return self.block();
            }
            "unless" => {
                self.next();
                self.expr()?;
                self.block()?;
                if self.is_kw("else") {
                    self.next();
                    self.block()?;
                }
                return Ok(());
            }
            "repeat" | "while" => {
                self.next();
                self.expr()?;
                if v == "repeat" && self.is_kw("times") {
                    self.next();
                }
                return self.block();
            }
            "stop" | "skip" => {
                self.next();
                return self.newline();
            }
            "todo" => {
                self.next();
                self.expect_kind(Kind::Text)?;
                return self.newline();
            }
            "gain" | "lose" => {
                self.next();
                if ![Kind::Int, Kind::Double, Kind::Percent].contains(&self.kind(0)) {
                    return self.fail(format!("`{}` needs an amount, for example `{} 10 gold`", v, v));
                }
                self.gain_tail()?;
                return self.newline();
            }
            "return" => {
                self.next();
                if self.kind(0) != Kind::Newline {
                    self.expr()?;
                }
                return self.newline();
            }
            "continue" => {
                self.next();
                return self.newline();
            }
            "image" if self.kind(1) == Kind::Text => {
                self.next();
                let t = self.val(0).to_string();
                self.text(&t)?;
                self.next();
                if self.is_kw("alt") {
                    self.next();
                    let t = self.val(0).to_string();
                    self.text(&t)?;
                    self.next();
                }
                return self.newline();
            }
            "pause" => {
                self.next();
                if self.kind(0) == Kind::Text {
                    let t = self.val(0).to_string();
                    self.text(&t)?;
                    self.next();
                }
                return self.newline();
            }
            "finish_game" => {
                self.next();
                if self.kind(0) == Kind::Text {
                    let t = self.val(0).to_string();
                    self.text(&t)?;
                    self.next();
                }
                return self.newline();
            }
            "force" => {
                self.next();
                self.expect_kw("next")?;
                self.scene_ref()?;
                if self.is_op("(") {
                    self.args()?;
                }
                return self.newline();
            }
            "takes" => {
                self.next();
                self.expect_kind(Kind::Int)?;
                self.ident()?;
                return self.newline();
            }
            "first_time" => {
                self.next();
                self.block()?;
                if self.is_kw("else") {
                    self.next();
                    self.block()?;
                }
                return Ok(());
            }
            "if" => return self.if_(),
            "for" => {
                self.next();
                self.expect_kw("each")?;
                self.ident()?;
                while self.is_op(",") {
                    self.next();
                    self.ident()?;
                }
                self.expect_kw("in")?;
                self.expr()?;
                if self.is_kw("where") {
                    self.next();
                    self.expr()?;
                }
                return self.block();
            }
            "match" => return self.match_(),
            "hub" | "choice" => return self.hub(),
            _ => {}
        }
        if is_reserved(&v) {
            return self.fail(format!("`{}` cannot start a statement here", v));
        }
        // assignment or call expression
        let e_is_call = self.postfix(true)?;
        if self.kind(0) == Kind::Name && (self.val(0) == "gains" || self.val(0) == "loses") {
            self.next();
            self.gain_tail()?;
            return self.newline();
        }
        if self.is_op(",") {
            while self.is_op(",") {
                self.next();
                self.postfix(true)?;
            }
            self.expect_op("=")?;
            self.expr()?;
        } else if self.kind(0) == Kind::Op && ["=", "+=", "-=", "*=", "/="].contains(&self.val(0)) {
            self.next();
            self.expr()?;
            self.duration()?;
        } else if !e_is_call {
            return self.fail("this line is not a statement. Did you mean to assign a value with `=`?");
        }
        self.newline()
    }

    fn duration(&mut self) -> R {
        if self.is_kw("lasting") {
            self.next();
            self.expect_kind(Kind::Int)?;
            self.ident()?;
        } else if self.is_kw("until") {
            self.next();
            self.expr()?;
        }
        Ok(())
    }

    fn gain_tail(&mut self) -> R {
        if [Kind::Int, Kind::Double, Kind::Percent].contains(&self.kind(0)) {
            self.sum()?;
            if self.is_kw("toward") {
                self.next();
                if self.kind(0) == Kind::Name && (self.val(0) == "max" || self.val(0) == "min") {
                    self.next();
                } else {
                    self.sum()?;
                }
            }
            if self.kind(0) == Kind::Name && self.val(0) != "lasting" && self.val(0) != "until" {
                self.ident()?;
            }
            self.duration()?;
        } else {
            self.expr()?;
        }
        Ok(())
    }

    fn if_(&mut self) -> R {
        self.next();
        self.expr()?;
        self.block()?;
        while self.is_kw("else") {
            self.next();
            if self.is_kw("if") {
                self.next();
                self.expr()?;
                self.block()?;
            } else {
                self.block()?;
                break;
            }
        }
        Ok(())
    }

    fn match_(&mut self) -> R {
        self.next();
        self.expr()?;
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("else") {
                self.next();
                self.block()?;
            } else {
                self.expr()?;
                while self.is_op(",") {
                    self.next();
                    self.expr()?;
                }
                self.block()?;
            }
        }
        self.next();
        Ok(())
    }

    fn hub(&mut self) -> R {
        let word = self.val(0).to_string();
        self.next();
        if self.is_kw("once") {
            self.next();
            self.expect_kw("each")?;
        }
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        if self.kind(0) == Kind::Dedent {
            return self.fail(format!("a {} needs at least one option", word));
        }
        let mut n_options = 0;
        while self.kind(0) != Kind::Dedent {
            if self.is_kw("else") {
                self.next();
                self.newline()?;
                self.expect_kind(Kind::Indent)?;
                while self.kind(0) != Kind::Dedent {
                    self.stmt()?;
                }
                self.next();
                if self.kind(0) != Kind::Dedent {
                    return self.fail("`else` must be the last option");
                }
                if n_options == 0 {
                    return self.fail(format!("`else` needs at least one option above it in the {}", word));
                }
                break;
            }
            n_options += 1;
            if self.is_kw("for") {
                self.next();
                self.expect_kw("each")?;
                self.ident()?;
                while self.is_op(",") {
                    self.next();
                    self.ident()?;
                }
                self.expect_kw("in")?;
                self.expr()?;
                if self.is_kw("where") {
                    self.next();
                    self.expr()?;
                }
                self.newline()?;
                self.expect_kind(Kind::Indent)?;
                if self.kind(0) == Kind::Dedent {
                    return self.fail("`for each` in a hub needs at least one option under it");
                }
                while self.kind(0) != Kind::Dedent {
                    self.hub_option()?;
                }
                self.next();
            } else {
                self.hub_option()?;
            }
        }
        self.next();
        Ok(())
    }

    fn hub_option(&mut self) -> R {
        if self.kind(0) != Kind::Text {
            return self.fail(format!("a hub option starts with quoted text or `for each`, found {}", self.describe()));
        }
        let t = self.val(0).to_string();
        self.text(&t)?;
        self.next();
        if self.is_kw("as") {
            self.next();
            self.ident()?;
        }
        if self.is_kw("if") || self.is_kw("unless") {
            self.next();
            self.expr()?;
        }
        if self.is_kw("needs") {
            self.next();
            self.expr()?;
        }
        if self.is_kw("once") {
            self.next();
            if self.is_kw("greyed") {
                self.next();
            }
        }
        self.newline()?;
        self.expect_kind(Kind::Indent)?;
        if self.is_kw("hint") && self.kind(1) == Kind::Text {
            self.next();
            let t = self.val(0).to_string();
            self.text(&t)?;
            self.next();
            self.newline()?;
        }
        while self.kind(0) != Kind::Dedent {
            self.stmt()?;
        }
        self.next();
        Ok(())
    }

    // ---- expressions
    fn expr(&mut self) -> R {
        self.or_()?;
        while self.is_op("??") {
            self.next();
            self.or_()?;
        }
        if self.is_kw("if") {
            self.next();
            self.or_()?;
            self.expect_kw("else")?;
            self.expr()?;
        }
        Ok(())
    }

    fn or_(&mut self) -> R {
        self.and_()?;
        while self.is_kw("or") {
            self.next();
            self.and_()?;
        }
        Ok(())
    }

    fn and_(&mut self) -> R {
        self.not_()?;
        while self.is_kw("and") {
            self.next();
            self.not_()?;
        }
        Ok(())
    }

    fn not_(&mut self) -> R {
        if self.is_kw("not") {
            self.next();
            return self.not_();
        }
        self.comparison()
    }

    fn span(&mut self) -> R {
        self.sum()?;
        if self.is_op("..") {
            self.next();
            self.sum()?;
        }
        Ok(())
    }

    fn is_cmp(&self) -> bool {
        self.kind(0) == Kind::Op && ["==", "!=", "<", "<=", ">", ">="].contains(&self.val(0))
    }

    fn comparison(&mut self) -> R {
        self.span()?;
        if self.is_cmp() {
            self.next();
            self.span()?;
        } else if self.is_kw("in") {
            self.next();
            self.span()?;
        } else if self.is_kw("not") && self.is_kw_at("in", 1) {
            self.next();
            self.next();
            self.span()?;
        }
        if self.is_cmp() {
            return self.fail("comparisons cannot be chained; use `and` (for example `1 < x and x < 5`)");
        }
        Ok(())
    }

    fn sum(&mut self) -> R {
        self.term()?;
        while self.kind(0) == Kind::Op && (self.val(0) == "+" || self.val(0) == "-") {
            self.next();
            self.term()?;
        }
        Ok(())
    }

    fn term(&mut self) -> R {
        self.unary()?;
        while self.kind(0) == Kind::Op && (self.val(0) == "*" || self.val(0) == "/" || self.val(0) == "%") {
            self.next();
            self.unary()?;
        }
        Ok(())
    }

    fn unary(&mut self) -> R {
        if self.is_op("-") {
            self.next();
            return self.unary();
        }
        self.postfix(false).map(|_| ())
    }

    /// Parse a primary with .field [index] (call) suffixes. Returns true if the final suffix was a call.
    fn postfix(&mut self, as_statement: bool) -> R<bool> {
        self.primary(as_statement)?;
        let mut last_call = false;
        loop {
            if self.is_op(".") {
                self.next();
                self.ident()?;
                last_call = false;
            } else if self.is_op("[") {
                self.next();
                if self.is_op(":") {
                    self.next();
                    if !self.is_op("]") {
                        self.expr()?;
                    }
                } else {
                    self.expr()?;
                    if self.is_op(":") {
                        self.next();
                        if !self.is_op("]") {
                            self.expr()?;
                        }
                    } else {
                        while self.is_op(",") {
                            self.next();
                            self.expr()?;
                        }
                    }
                }
                self.expect_op("]")?;
                last_call = false;
            } else if self.is_op("(") {
                self.args()?;
                last_call = true;
            } else {
                return Ok(last_call);
            }
        }
    }

    fn primary(&mut self, _as_statement: bool) -> R {
        let (k, v) = (self.kind(0), self.val(0).to_string());
        if k == Kind::Int || k == Kind::Double {
            self.next();
        } else if k == Kind::Percent {
            self.next();
            if self.is_kw("of") {
                self.next();
                self.postfix(false)?;
            }
        } else if k == Kind::Text {
            self.text(&v)?;
            self.next();
        } else if k == Kind::Name && (v == "true" || v == "false") {
            self.next();
        } else if k == Kind::Name {
            self.ident()?;
        } else if self.is_op("(") {
            self.next();
            if self.is_op(")") {
                self.next();
            } else {
                self.expr()?;
                if self.is_op(",") {
                    while self.is_op(",") {
                        self.next();
                        if self.is_op(")") {
                            break;
                        }
                        self.expr()?;
                    }
                }
                self.expect_op(")")?;
            }
        } else if self.is_op("[") {
            self.next();
            let mut first = true;
            while !self.is_op("]") {
                self.expr()?;
                if first && self.is_kw("for") {
                    self.comp_tail()?;
                    break;
                }
                first = false;
                if self.is_op(",") {
                    self.next();
                } else if !self.is_op("]") {
                    return self.fail(format!("expected `,` or `]` here, found {}", self.describe()));
                }
            }
            self.next();
        } else if self.is_op("{") {
            self.next();
            if !self.is_op("}") {
                self.expr()?;
                let is_map = self.is_op(":");
                loop {
                    if is_map {
                        if !self.is_op(":") {
                            return self.fail("a map needs `key: value` for every item; a set has only values");
                        }
                        self.next();
                        self.expr()?;
                    } else if self.is_op(":") {
                        return self.fail("a map needs `key: value` for every item; a set has only values");
                    }
                    if self.is_op(",") {
                        self.next();
                        if self.is_op("}") {
                            break;
                        }
                        self.expr()?;
                    } else {
                        break;
                    }
                }
            }
            self.expect_op("}")?;
        } else {
            return self.fail(format!("expected a value here, found {}", self.describe()));
        }
        Ok(())
    }

    fn comp_tail(&mut self) -> R {
        self.expect_kw("for")?;
        self.ident()?;
        self.expect_kw("in")?;
        self.or_()?;
        if self.is_kw("where") {
            self.next();
            self.expr()?;
        }
        Ok(())
    }

    fn args(&mut self) -> R {
        self.expect_op("(")?;
        while !self.is_op(")") {
            if self.kind(0) == Kind::Name && self.is_op_at("=", 1) {
                self.next();
                self.next();
            }
            let is_query_shape = self.kind(0) == Kind::Name && self.is_kw_at("in", 1);
            self.expr()?;
            if self.is_kw("where") || self.is_kw("by") {
                if !is_query_shape {
                    return self.fail("a query reads like `n in Npc where n.mood < 20` or `n in Npc by n.mood`");
                }
                if self.is_kw("where") {
                    self.next();
                    self.expr()?;
                }
                if self.is_kw("by") {
                    self.next();
                    self.expr()?;
                }
            } else if self.is_kw("for") {
                self.comp_tail()?;
            }
            if self.is_op(",") {
                self.next();
            } else if !self.is_op(")") {
                return self.fail(format!("expected `,` or `)` here, found {}", self.describe()));
            }
        }
        self.next();
        Ok(())
    }

    // ---- text with {interpolation}
    fn text(&self, s: &str) -> R {
        sub_parse_text(&s.chars().collect::<Vec<_>>(), self.line())
    }
}

fn cs(s: &[char]) -> String {
    s.iter().collect()
}

/// Split on `ch` at brace depth 0, honouring backslash escapes and skipping nested quoted text.
pub fn split_top(s: &[char], ch: char) -> R<Vec<Vec<char>>> {
    let mut parts: Vec<Vec<char>> = Vec::new();
    let mut depth: i64 = 0;
    let mut cur: Vec<char> = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == '\\' {
            let end = (i + 2).min(s.len());
            cur.extend_from_slice(&s[i..end]);
            i += 2;
            continue;
        }
        if c == '"' {
            let k = scan_string(s, i + 1, 0)?;
            cur.extend_from_slice(&s[i..k + 1]);
            i = k + 1;
            continue;
        }
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
        }
        if c == ch && depth == 0 {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        i += 1;
    }
    parts.push(cur);
    Ok(parts)
}

fn parse_expr_string(s: &[char], line: usize) -> R {
    let trimmed: Vec<char> = cs(s).trim().chars().collect();
    let (toks, _) = lex_line(&trimmed, line, 0)?;
    let mut toks: Vec<Tok> = toks.into_iter().map(|t| Tok { line, ..t }).collect();
    toks.push(Tok { kind: Kind::Newline, val: String::new(), line });
    toks.push(Tok { kind: Kind::Eof, val: String::new(), line });
    let mut p = Parser::new(toks);
    p.expr()?;
    if p.kind(0) != Kind::Newline {
        return err(format!("unexpected {} inside {{ }}", p.describe()), line);
    }
    Ok(())
}

pub fn sub_parse_text(s: &[char], line: usize) -> R {
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == '\\' {
            match s.get(i + 1) {
                Some('"') | Some('\\') | Some('n') | Some('{') | Some('}') | Some('|') => {}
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
            interpolation(&s[i + 1..j - 1], line)?;
            i = j;
        } else if c == '}' {
            return err("a `}` in this text has no matching `{` (write `\\}` for a literal brace)", line);
        } else {
            i += 1;
        }
    }
    Ok(())
}

fn cond_part(p: &[char], line: usize, first: bool) -> R {
    let body = &p[(if first { 3 } else { 8 }).min(p.len())..];
    let head = split_top(body, ':')?;
    if head.len() < 2 {
        return err("`{if ...}` needs a `:` after the condition", line);
    }
    parse_expr_string(&head[0], line)?;
    let rest: Vec<String> = head[1..].iter().map(|h| cs(h)).collect();
    let joined: Vec<char> = rest.join(":").chars().collect();
    sub_parse_text(&joined, line)
}

fn interpolation(body: &[char], line: usize) -> R {
    let b_owned: Vec<char> = cs(body).trim().chars().collect();
    let b: &[char] = &b_owned;
    let bs = cs(b);
    if bs.starts_with("if ") {
        let parts = split_top(b, '|')?;
        cond_part(&parts[0], line, true)?;
        for (k, p) in parts.iter().enumerate().skip(1) {
            if cs(p).starts_with("else if ") {
                cond_part(p, line, false)?;
            } else if k == parts.len() - 1 {
                sub_parse_text(p, line)?;
            } else {
                return err("in `{if ...}`, only the last alternative may be a plain text", line);
            }
        }
        return Ok(());
    }
    for word in ["bold", "italic", "once"] {
        let pre = format!("{}:", word);
        if bs.starts_with(&pre) {
            let rest: Vec<char> = b[pre.chars().count()..].iter().skip_while(|c| **c == ' ').cloned().collect();
            return sub_parse_text(&rest, line);
        }
    }
    if bs.starts_with("link:") {
        let pieces = split_top(&b[5..], '|')?;
        if pieces.len() != 2 {
            return err("`{link: words | https://address}` needs the words and the address, split by `|`", line);
        }
        sub_parse_text(&cs(&pieces[0]).trim().chars().collect::<Vec<_>>(), line)?;
        sub_parse_text(&cs(&pieces[1]).trim().chars().collect::<Vec<_>>(), line)?;
        return Ok(());
    }
    if bs.starts_with("option ") {
        let head = split_top(&b[7..], ':')?;
        if head.len() >= 2 {
            let rest: Vec<char> = head[1..].iter().map(|h| cs(h)).collect::<Vec<_>>().join(":").chars().collect();
            let alts = split_top(&rest, '|')?;
            if alts.len() < 2 {
                return err("`{option n: a|b|c}` needs at least two alternatives", line);
            }
            parse_expr_string(&head[0], line)?;
            for a in &alts {
                sub_parse_text(a, line)?;
            }
            return Ok(());
        }
    }
    for mode in ["cycle", "stick"] {
        let pre = format!("{}:", mode);
        if bs.starts_with(&pre) {
            let rest: Vec<char> = b[pre.chars().count()..].to_vec();
            let parts = split_top(&rest, '|')?;
            if parts.len() < 2 {
                return err(format!("`{{{}: ...}}` needs at least two alternatives", mode), line);
            }
            for a in &parts {
                sub_parse_text(a, line)?;
            }
            return Ok(());
        }
    }
    let parts = split_top(b, '|')?;
    if parts.len() >= 2 {
        for a in &parts {
            sub_parse_text(a, line)?;
        }
        Ok(())
    } else {
        parse_expr_string(b, line)
    }
}
