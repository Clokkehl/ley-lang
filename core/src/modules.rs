//! `import`: bring a library file into a project under an alias. Port of proto/ley_proto/modules.py.
//!
//! ```text
//! import combat as fight        # reads libs/combat.ley
//! fight.attack(guard)           # a function from that file
//! ```
//!
//! Every top-level name a library declares is renamed to `alias.name`, in the library and in the code that uses it.
use crate::ast::*;
use crate::{LeyError, R};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub fn exports(items: &[Item]) -> HashSet<String> {
    let mut out = HashSet::new();
    for it in items {
        match it {
            Item::Enum(e) => {
                out.insert(e.name.clone());
                out.extend(e.values.iter().cloned());
            }
            Item::Grammar(g) => { out.insert(g.name.clone()); }
            Item::Var(v) => { out.insert(v.name.clone()); }
            Item::Fn(f) => { out.insert(f.name.clone()); }
            Item::Trait(t) => { out.insert(t.name.clone()); }
            Item::Record(r) => { out.insert(r.name.clone()); }
            Item::Event(e) => { out.insert(e.name.clone()); }
            Item::Rule(r) => { out.insert(r.name.clone()); }
            Item::Modifier(m) => { out.insert(m.name.clone()); }
            Item::Relation(r) => { out.insert(r.name.clone()); }
            Item::Entity(e) => { out.insert(e.name.clone()); }
            Item::Scene(s) => { out.insert(s.name.clone()); }
            Item::Instance(i) => { out.insert(i.name.clone()); }
            Item::Import(_) => {}
        }
    }
    out
}

enum Mode<'a> {
    Rename(&'a HashSet<String>, &'a str),
    Uses(&'a HashMap<String, HashSet<String>>),
    Locals(&'a HashSet<String>, &'a str),
}

struct Tx<'a> {
    mode: Mode<'a>,
    err: Option<LeyError>,
}

impl<'a> Tx<'a> {
    fn s(&self, x: &str) -> String {
        match &self.mode {
            Mode::Rename(names, alias) if names.contains(x) => format!("{}.{}", alias, x),
            _ => x.to_string(),
        }
    }
    fn so(&self, x: &Option<String>) -> Option<String> {
        x.as_ref().map(|v| self.s(v))
    }
    fn local(&mut self, name: &str, line: usize) {
        if let Mode::Locals(names, lib) = &self.mode {
            if names.contains(name) && self.err.is_none() {
                self.err = Some(LeyError::new(
                    format!("in library `{}`: `{}` is both a top-level name and a parameter or loop variable; rename one of them", lib, name),
                    line,
                ));
            }
        }
    }

    fn parts(&mut self, ps: &[Part]) -> Vec<Part> {
        ps.iter()
            .map(|p| match p {
                Part::Lit(s) => Part::Lit(s.clone()),
                Part::Interp(e) => Part::Interp(self.expr(e)),
                Part::Cond { branches, otherwise } => Part::Cond {
                    branches: branches.iter().map(|(c, b)| (self.expr(c), self.parts(b))).collect(),
                    otherwise: otherwise.as_ref().map(|o| self.parts(o)),
                },
                Part::Variants { mode, alts, site } => Part::Variants { mode: *mode, alts: alts.iter().map(|a| self.parts(a)).collect(), site: *site },
            })
            .collect()
    }

    fn text(&mut self, t: &Rc<Text>) -> Rc<Text> {
        Rc::new(Text { parts: self.parts(&t.parts), line: t.line })
    }

    fn bx(&mut self, e: &Expr) -> Box<Expr> {
        Box::new(self.expr(e))
    }

    fn args(&mut self, a: &[(Option<String>, Expr)]) -> Vec<(Option<String>, Expr)> {
        a.iter().map(|(n, e)| (n.clone(), self.expr(e))).collect()
    }

    fn expr(&mut self, e: &Expr) -> Expr {
        match e {
            Expr::Num(n) => Expr::Num(n.clone()),
            Expr::Bool(b) => Expr::Bool(*b),
            Expr::Pct(p) => Expr::Pct(*p),
            Expr::PctOf(p, x, l) => Expr::PctOf(*p, self.bx(x), *l),
            Expr::Text(t) => Expr::Text(self.text(t)),
            Expr::Name(n, l) => Expr::Name(self.s(n), *l),
            Expr::Attr(o, n, l) => {
                let inner = self.bx(o);
                if let Mode::Uses(tables) = &self.mode {
                    if let Expr::Name(id, _) = &*inner {
                        if let Some(names) = tables.get(id) {
                            let full = format!("{}.{}", id, n);
                            if names.contains(&full) {
                                return Expr::Name(full, *l);
                            }
                            if self.err.is_none() {
                                self.err = Some(LeyError::new(format!("library `{}` has nothing called `{}`", id, n), *l));
                            }
                        }
                    }
                }
                Expr::Attr(inner, n.clone(), *l)
            }
            Expr::Index(o, a, l) => Expr::Index(self.bx(o), a.iter().map(|x| self.expr(x)).collect(), *l),
            Expr::Slice(o, lo, hi, l) => Expr::Slice(self.bx(o), lo.as_ref().map(|x| self.bx(x)), hi.as_ref().map(|x| self.bx(x)), *l),
            Expr::Call(f, a, l) => Expr::Call(self.bx(f), self.args(a), *l),
            Expr::Bin(op, a, b, l) => Expr::Bin(*op, self.bx(a), self.bx(b), *l),
            Expr::Neg(x, l) => Expr::Neg(self.bx(x), *l),
            Expr::Not(x, l) => Expr::Not(self.bx(x), *l),
            Expr::And(a, b) => Expr::And(self.bx(a), self.bx(b)),
            Expr::Or(a, b) => Expr::Or(self.bx(a), self.bx(b)),
            Expr::Compare(op, a, b, l) => Expr::Compare(op, self.bx(a), self.bx(b), *l),
            Expr::List(v) => Expr::List(v.iter().map(|x| self.expr(x)).collect()),
            Expr::Tuple(v) => Expr::Tuple(v.iter().map(|x| self.expr(x)).collect()),
            Expr::Set(v) => Expr::Set(v.iter().map(|x| self.expr(x)).collect()),
            Expr::Map(v) => Expr::Map(v.iter().map(|(k, x)| (self.expr(k), self.expr(x))).collect()),
            Expr::Range(a, b, l) => Expr::Range(self.bx(a), self.bx(b), *l),
            Expr::Ternary(a, b, c) => Expr::Ternary(self.bx(a), self.bx(b), self.bx(c)),
            Expr::Coalesce(a, b) => Expr::Coalesce(self.bx(a), self.bx(b)),
            Expr::Query(q) => {
                self.local(&q.var, q.line);
                Expr::Query(Rc::new(QueryNode {
                    var: q.var.clone(),
                    src: self.expr(&q.src),
                    wher: q.wher.as_ref().map(|x| self.expr(x)),
                    by: q.by.as_ref().map(|x| self.expr(x)),
                    line: q.line,
                }))
            }
            Expr::ListComp(c) => {
                self.local(&c.var, c.line);
                Expr::ListComp(Rc::new(CompNode {
                    expr: self.expr(&c.expr),
                    var: c.var.clone(),
                    src: self.expr(&c.src),
                    wher: c.wher.as_ref().map(|x| self.expr(x)),
                    line: c.line,
                }))
            }
        }
    }

    fn block(&mut self, b: &Block) -> Block {
        Rc::new(b.iter().map(|s| self.stmt(s)).collect())
    }

    fn assign(&mut self, a: &Rc<AssignNode>) -> Rc<AssignNode> {
        Rc::new(AssignNode {
            targets: a.targets.iter().map(|t| self.expr(t)).collect(),
            op: a.op.clone(),
            value: self.expr(&a.value),
            line: a.line,
            lasting: a.lasting.clone(),
            until: a.until.as_ref().map(|u| self.expr(u)),
            gain: a.gain,
            is_let: a.is_let,
            toward: a.toward.as_ref().map(|t| match t {
                Toward::Max => Toward::Max,
                Toward::Min => Toward::Min,
                Toward::To(e) => Toward::To(self.expr(e)),
            }),
        })
    }

    fn stmt(&mut self, s: &Stmt) -> Stmt {
        match s {
            Stmt::Narrate(t) => Stmt::Narrate(self.text(t)),
            Stmt::Assign(a) => Stmt::Assign(self.assign(a)),
            Stmt::CallScene { name, args, line } => Stmt::CallScene { name: self.s(name), args: self.args(args), line: *line },
            Stmt::Fire { name, args, line, after, at } => Stmt::Fire {
                name: self.s(name),
                args: self.args(args),
                line: *line,
                after: after.clone(),
                at: at.as_ref().map(|(u, e)| (u.clone(), self.expr(e))),
            },
            Stmt::Return(e) => Stmt::Return(e.as_ref().map(|x| self.expr(x))),
            Stmt::Continue => Stmt::Continue,
            Stmt::Finish(t) => Stmt::Finish(t.as_ref().map(|x| self.text(x))),
            Stmt::Force { name, args, line } => Stmt::Force { name: self.s(name), args: self.args(args), line: *line },
            Stmt::Takes { n, unit, line } => Stmt::Takes { n: *n, unit: unit.clone(), line: *line },
            Stmt::If { cond, body, orelse, line, unless } => Stmt::If { cond: self.expr(cond), body: self.block(body), orelse: self.block(orelse), line: *line, unless: *unless },
            Stmt::ForEach { names, iter, body, line, wher } => {
                for n in names {
                    self.local(n, *line);
                }
                Stmt::ForEach { names: names.clone(), iter: self.expr(iter), body: self.block(body), line: *line, wher: wher.as_ref().map(|w| self.expr(w)) }
            }
            Stmt::Match { subject, arms, orelse } => Stmt::Match {
                subject: self.expr(subject),
                arms: arms.iter().map(|(es, b)| (es.iter().map(|e| self.expr(e)).collect(), self.block(b))).collect(),
                orelse: self.block(orelse),
            },
            Stmt::Hub { options, line, repeating, once_each } => Stmt::Hub {
                repeating: *repeating,
                once_each: *once_each,
                options: options
                    .iter()
                    .map(|o| HubOption {
                        text: self.text(&o.text),
                        guard: o.guard.as_ref().map(|g| self.expr(g)),
                        body: self.block(&o.body),
                        hint: o.hint.as_ref().map(|h| self.text(h)),
                        needs: o.needs.as_ref().map(|g| self.expr(g)),
                        once: o.once,
                        greyed: o.greyed,
                        label: o.label.clone(),
                        fallback: o.fallback,
                        each: o.each.as_ref().map(|e| Rc::new(HubEach { names: e.names.clone(), iter: self.expr(&e.iter), wher: e.wher.as_ref().map(|w| self.expr(w)) })),
                    })
                    .collect(),
                line: *line,
            },
            Stmt::FirstTime { body, orelse, site } => Stmt::FirstTime { body: self.block(body), orelse: self.block(orelse), site: *site },
            Stmt::ExprStmt(e) => Stmt::ExprStmt(self.expr(e)),
            Stmt::After { count, unit, body, line } => Stmt::After { count: *count, unit: unit.clone(), body: self.block(body), line: *line },
            Stmt::GainItem { subject, item, sign, line } => Stmt::GainItem { subject: self.expr(subject), item: self.expr(item), sign: *sign, line: *line },
            Stmt::Repeat { count, body, line } => Stmt::Repeat { count: self.expr(count), body: self.block(body), line: *line },
            Stmt::While { cond, body, line } => Stmt::While { cond: self.expr(cond), body: self.block(body), line: *line },
            Stmt::Stop(l) => Stmt::Stop(*l),
            Stmt::Skip(l) => Stmt::Skip(*l),
            Stmt::Todo(t) => Stmt::Todo(self.text(t)),
        }
    }

    fn typ(&self, t: &TypeRef) -> TypeRef {
        TypeRef { name: self.s(&t.name), lo: t.lo.clone(), hi: t.hi.clone() }
    }

    fn field(&mut self, f: &FieldDecl) -> FieldDecl {
        FieldDecl { name: f.name.clone(), typ: f.typ.as_ref().map(|t| self.typ(t)), value: f.value.as_ref().map(|v| self.expr(v)) }
    }

    fn func(&mut self, f: &Rc<FnDecl>) -> Rc<FnDecl> {
        for p in &f.params {
            self.local(p, 0);
        }
        Rc::new(FnDecl { name: self.s(&f.name), params: f.params.clone(), defaults: f.defaults.iter().map(|(n, e)| (n.clone(), self.expr(e))).collect(), body: self.block(&f.body), line: f.line })
    }

    fn trigger(&mut self, t: &Rc<Trigger>) -> Rc<Trigger> {
        Rc::new(Trigger {
            kind: t.kind.clone(),
            count: t.count,
            unit: t.unit.clone(),
            event: self.s(&t.event),
            event_params: t.event_params.clone(),
            each_var: t.each_var.clone(),
            each_expr: t.each_expr.as_ref().map(|e| self.expr(e)),
            cond: t.cond.as_ref().map(|e| self.expr(e)),
            chance: t.chance,
            cooldown: t.cooldown.clone(),
            rule: self.s(&t.rule),
            body: self.block(&t.body),
            line: t.line,
        })
    }

    fn item(&mut self, it: &Item) -> Item {
        match it {
            Item::Import(i) => Item::Import(ImportDecl { path: i.path.clone(), alias: i.alias.clone(), line: i.line }),
            Item::Enum(e) => Item::Enum(EnumDecl { name: self.s(&e.name), values: e.values.iter().map(|v| self.s(v)).collect(), line: e.line }),
            Item::Grammar(g) => Item::Grammar(Rc::new(GrammarDecl {
                name: self.s(&g.name),
                rules: g.rules.iter().map(|r| GrammarRule { name: r.name.clone(), alts: r.alts.iter().map(|a| self.text(a)).collect(), line: r.line, weights: r.weights.clone() }).collect(),
                line: g.line,
            })),
            Item::Var(v) => Item::Var(VarDecl { name: self.s(&v.name), typ: v.typ.as_ref().map(|t| self.typ(t)), value: self.expr(&v.value), line: v.line }),
            Item::Entity(e) => Item::Entity(Rc::new(EntityDecl {
                name: self.s(&e.name),
                parent: self.so(&e.parent),
                traits: e.traits.iter().map(|t| self.s(t)).collect(),
                fields: e.fields.iter().map(|f| self.field(f)).collect(),
                fns: e.fns.iter().map(|f| self.func(f)).collect(),
                triggers: e.triggers.iter().map(|t| self.trigger(t)).collect(),
                line: e.line,
            })),
            Item::Trait(t) => Item::Trait(Rc::new(TraitDecl {
                name: self.s(&t.name),
                fields: t.fields.iter().map(|f| self.field(f)).collect(),
                fns: t.fns.iter().map(|f| self.func(f)).collect(),
                triggers: t.triggers.iter().map(|x| self.trigger(x)).collect(),
                line: t.line,
            })),
            Item::Instance(i) => Item::Instance(InstanceDecl {
                typ: self.s(&i.typ),
                name: self.s(&i.name),
                values: i.values.iter().map(|(k, v)| (k.clone(), self.expr(v))).collect(),
                line: i.line,
            }),
            Item::Record(r) => Item::Record(RecordDecl { name: self.s(&r.name), fields: r.fields.iter().map(|f| self.field(f)).collect(), line: r.line }),
            Item::Relation(r) => Item::Relation(RelationDecl {
                name: self.s(&r.name),
                typ: self.typ(&r.typ),
                value: r.value.as_ref().map(|v| self.expr(v)),
                a: self.s(&r.a),
                b: self.s(&r.b),
                symmetric: r.symmetric,
                line: r.line,
            }),
            Item::Fn(f) => Item::Fn(self.func(f)),
            Item::Event(e) => Item::Event(EventDecl { name: self.s(&e.name), params: e.params.clone(), line: e.line }),
            Item::Rule(r) => Item::Rule(Rc::new(RuleDecl {
                name: self.s(&r.name),
                triggers: r.triggers.iter().map(|t| self.trigger(t)).collect(),
                priority: r.priority,
                line: r.line,
            })),
            Item::Scene(s) => {
                for p in &s.params {
                    self.local(p, 0);
                }
                Item::Scene(Rc::new(SceneDecl {
                    file: s.file.clone(),
                    name: self.s(&s.name),
                    params: s.params.clone(),
                    defaults: s.defaults.iter().map(|(n, e)| (n.clone(), self.expr(e))).collect(),
                    when: s.when.as_ref().map(|e| self.expr(e)),
                    priority: s.priority,
                    once: s.once,
                    takes: s.takes.clone(),
                    body: self.block(&s.body),
                    line: s.line,
                    sequence: self.so(&s.sequence),
                    whenever: s.whenever.as_ref().map(|e| self.expr(e)),
                    on_event: self.so(&s.on_event),
                    cooldown: s.cooldown.clone(),
                    chance: s.chance,
                    tags: s.tags.clone(),
                }))
            }
            Item::Modifier(m) => Item::Modifier(Rc::new(ModifierDecl {
                name: self.s(&m.name),
                priority: m.priority,
                clauses: m
                    .clauses
                    .iter()
                    .map(|c| ModClause {
                        cond: self.expr(&c.cond),
                        var: c.var.clone(),
                        it: c.it.as_ref().map(|e| self.expr(e)),
                        body: c.body.iter().map(|a| self.assign(a)).collect(),
                    })
                    .collect(),
                line: m.line,
            })),
        }
    }
}

fn run_tx(items: &[Item], mode: Mode) -> R<Vec<Item>> {
    let mut tx = Tx { mode, err: None };
    let out: Vec<Item> = items.iter().map(|i| tx.item(i)).collect();
    match tx.err {
        Some(e) => Err(e),
        None => Ok(out),
    }
}

pub fn find_library(root: &Path, path: &str) -> R<PathBuf> {
    let rel = path.replace('.', "/");
    for cand in [root.join("libs").join(format!("{}.ley", rel)), root.join("libs").join(&rel).join("main.ley")] {
        if cand.is_file() {
            return Ok(cand);
        }
    }
    Err(LeyError::new(format!("cannot find library `{}`; put it in `libs/{}.ley` in the project folder", path, rel), 0))
}

pub fn resolve_imports(items: Vec<Item>, root: &Path) -> R<Vec<Item>> {
    resolve(items, root, &[])
}

fn resolve(items: Vec<Item>, root: &Path, stack: &[PathBuf]) -> R<Vec<Item>> {
    let mut imports = vec![];
    let mut rest = vec![];
    for i in items {
        match i {
            Item::Import(x) => imports.push(x),
            o => rest.push(o),
        }
    }
    let mut tables: HashMap<String, HashSet<String>> = HashMap::new();
    let mut extra: Vec<Item> = vec![];
    let mut seen = HashSet::new();
    for imp in &imports {
        let alias = imp.alias.clone().unwrap_or_else(|| imp.path.split('.').last().unwrap().to_string());
        if !seen.insert(alias.clone()) {
            return Err(LeyError::new(format!("the import name `{}` is used twice", alias), imp.line));
        }
        let fp = find_library(root, &imp.path)?;
        if stack.contains(&fp) {
            return Err(LeyError::new(format!("library `{}` imports itself (directly or through another library)", imp.path), imp.line));
        }
        let src = std::fs::read_to_string(&fp).map_err(|e| LeyError::new(format!("cannot read {}: {}", fp.display(), e), 0))?;
        let parsed = crate::parse_file(&src, &fp.to_string_lossy())?;
        let mut st = stack.to_vec();
        st.push(fp.clone());
        let flat = resolve(parsed, root, &st)?;
        let names = exports(&flat);
        run_tx(&flat, Mode::Locals(&names, &imp.path))?;
        let pre = run_tx(&flat, Mode::Rename(&names, &alias))?;
        tables.insert(alias.clone(), names.iter().map(|x| format!("{}.{}", alias, x)).collect());
        extra.extend(pre);
    }
    if !tables.is_empty() {
        rest = run_tx(&rest, Mode::Uses(&tables))?;
    }
    extra.extend(rest);
    Ok(extra)
}
