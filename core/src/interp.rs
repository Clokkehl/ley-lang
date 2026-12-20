//! The runtime, part 1: the world, names, and expressions. Port of proto/ley_proto/interp.py (see exec.rs for
//! statements, scenes and the game loop; builtins.rs for the standard library).
use crate::ast::*;
use crate::builtins;
use crate::config::Config;
use crate::difflib::get_close_matches;
use crate::rng::LeyRandom;
use crate::value::*;
use crate::{LeyError, R};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub enum Sig {
    Err(LeyError),
    /// the player typed `back` or `load`: stop so the tool can replay up to a chosen point
    Reload,
    Return(Value),
    Continue,
    Finish,
    Stop(usize),
    Skip(usize),
}

impl From<LeyError> for Sig {
    fn from(e: LeyError) -> Sig {
        Sig::Err(e)
    }
}

pub type X<T = Value> = Result<T, Sig>;

pub fn err<T>(msg: impl Into<String>, line: usize) -> X<T> {
    Err(Sig::Err(LeyError::new(msg, line)))
}

pub fn missing<T>(msg: impl Into<String>, line: usize) -> X<T> {
    Err(Sig::Err(LeyError::missing(msg, line)))
}

#[derive(Clone, Default)]
pub struct Frame {
    pub locals: Vec<(Rc<str>, Value)>,
    pub self_obj: Option<Rc<Obj>>,
    pub lets: Vec<(String, usize)>,
}

impl Frame {
    pub fn new() -> Frame {
        Frame::default()
    }
    pub fn with_self(o: Rc<Obj>) -> Frame {
        Frame { locals: vec![], self_obj: Some(o), lets: vec![] }
    }
    pub fn get(&self, n: &str) -> Option<&Value> {
        self.locals.iter().find(|(k, _)| &**k == n).map(|(_, v)| v)
    }
    pub fn has(&self, n: &str) -> bool {
        self.locals.iter().any(|(k, _)| &**k == n)
    }
    pub fn set(&mut self, n: &str, v: Value) {
        if let Some(e) = self.locals.iter_mut().find(|(k, _)| &**k == n) {
            e.1 = v;
        } else {
            self.locals.push((n.into(), v));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TypeKind {
    Entity,
    Record,
}

pub struct TypeInfo {
    pub kind: TypeKind,
    pub name: String,
    pub parent: Option<String>,
    pub trait_names: Vec<String>,
    pub fields: Vec<(String, FieldDecl)>,
    pub triggers: Vec<Rc<Trigger>>,
    pub ranges: HashMap<String, (Num, Num)>,
    pub fns: HashMap<String, Rc<FnDecl>>,
    pub flat: bool,
    pub decl: Option<Rc<EntityDecl>>,
    pub rdecl_line: usize,
}

pub struct Temp {
    pub key: (usize, String),
    pub op: String,
    pub val: Value,
    pub pct: bool,
    pub exp: Option<i64>,
    pub until: Option<(Expr, Frame)>,
    pub done: bool,
}

pub enum Sched {
    Body(Block, Frame),
    Fire(String, Vec<Value>),
}

pub struct RuleEntry {
    pub prio: i64,
    pub tr: Rc<Trigger>,
    pub name: String,
}

pub enum Chooser {
    Random,
    /// choices to play first (1-based), then the random player
    Scripted(Vec<usize>, usize),
    /// a person at the keyboard: choices to replay first (a loaded save), then numbers typed; `save FILE` writes a save
    /// goal search: forced choices first, then the seeded player; records how many options each choice had
    Search { prefix: Vec<usize>, sizes: Vec<usize>, taken: Vec<usize> },
    Interactive { project: String, seed: i64, replay: Vec<usize>, picks: Vec<String>, migrate: bool, idx: usize, recap: bool },
}

/// What the tool should replay after `back`, `back NAME` or `load NAME`.
#[derive(Debug, Clone)]
pub struct Reload {
    pub choices: Vec<usize>,
    pub picks: Vec<String>,
    pub answers: Vec<String>,
    pub migrate: bool,
}

/// Which hub options were declared, offered and chosen; filled in by `ley test --every-option`.
#[derive(Default, Debug)]
pub struct HubLog {
    pub declared: std::collections::BTreeSet<(usize, String)>,
    pub offered: std::collections::BTreeSet<(usize, String)>,
    pub chosen: std::collections::BTreeSet<(usize, String)>,
}

/// A hub option's text as written, with each `{...}` shown as {...}; used in reports.
pub fn option_label(t: &crate::ast::Text) -> String {
    t.parts.iter().map(|p| if let crate::ast::Part::Lit(s) = p { s.as_str() } else { "{...}" }).collect()
}

pub struct Game {
    pub cfg: Config,
    pub chooser: Chooser,
    pub echo: bool,
    pub out: Vec<String>,
    pub warnings: Vec<((String, String), i64)>,
    pub rngs: HashMap<&'static str, LeyRandom>,
    pub times: HashMap<(char, String), i64>,
    pub last: HashMap<(char, String), i64>,
    pub cd: HashMap<(usize, usize), i64>,
    pub sched: Vec<(i64, i64, Sched)>,
    pub site_rngs: HashMap<String, LeyRandom>,
    pub depth: i64,
    pub out_chars: i64,
    pub choice_log: Vec<usize>,
    pub sched_seq: i64,
    pub temp: Vec<Temp>,
    pub rule_names: HashSet<String>,
    pub tick_no: i64,
    pub globals: HashMap<String, Value>,
    pub gtypes: HashMap<String, String>,
    pub granges: HashMap<String, (Num, Num)>,
    pub enums: HashMap<String, Rc<EnumDecl>>,
    pub grammars: HashMap<String, Rc<GrammarDecl>>,
    pub gram_last: HashMap<(String, String), usize>,
    pub gram_table: HashMap<(String, String), Vec<i64>>,
    pub enum_vals: HashMap<String, Value>,
    pub types: HashMap<String, TypeInfo>,
    pub type_order: Vec<String>,
    pub traits: HashMap<String, Rc<TraitDecl>>,
    pub instances: HashMap<String, Value>,
    pub inst_order: Vec<Rc<Obj>>,
    pub relations: HashMap<String, Value>,
    pub rel_ranges: HashMap<String, (Num, Num)>,
    pub events: HashMap<String, Rc<EventDecl>>,
    pub fns: HashMap<String, Rc<FnDecl>>,
    pub scenes: HashMap<String, Rc<SceneDecl>>,
    pub scene_order: Vec<String>,
    pub rules: Vec<RuleEntry>,
    pub queue: Vec<(String, Vec<Value>)>,
    pub played: HashSet<String>,
    pub visits: HashMap<String, i64>,
    pub first_seen: HashSet<(usize, String)>,
    pub sites: HashMap<usize, usize>,
    pub forced: Option<(String, Vec<Value>)>,
    pub finished: bool,
    pub ending: Option<String>,
    pub stop: Option<String>,
    pub cost: i64,
    pub scene_count: i64,
    pub cur_scene: Option<String>,
    pub modifiers: Vec<Rc<ModifierDecl>>,
    pub eff: HashMap<(usize, String), Vec<(String, Value, bool)>>,
    pub eff_dirty: bool,
    pub raw: i64,
    pub prev: HashMap<(usize, usize, usize), bool>,
    pub pending: Vec<(i64, usize, Rc<SceneDecl>, Vec<Value>)>,
    pub settling: bool,
    pub seq: HashMap<String, Vec<String>>,
    pub in_call: bool,
    pub hints: Vec<Option<String>>,
    pub used_options: HashSet<(usize, Option<HKey>)>,
    pub unlocked: Vec<String>,
    pub hub_log: Option<HubLog>,
    pub answer_queue: Vec<String>,
    pub answers_log: Vec<String>,
    pub live_ask: bool,
    pub locked: Vec<(String, String)>,
    pub restart: bool,
    pub in_stats: bool,
    pub pick_log: Vec<String>,
    pub answer_marks: Vec<usize>,
    pub checkpoints: Vec<(String, usize, usize)>,
    pub reload: Option<Reload>,
    pub picked_label: String,
    pub picked_n: i64,
}

pub fn pyrepr_str(s: &str) -> String {
    let dq = s.contains('\'') && !s.contains('"');
    let q = if dq { '"' } else { '\'' };
    let mut out = String::new();
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

fn num_f(n: &Num) -> f64 {
    match n {
        Num::I(i) => *i as f64,
        Num::F(f) => *f,
    }
}

pub fn fmt_num(n: &Num) -> String {
    match n {
        Num::I(i) => i.to_string(),
        Num::F(f) => fmt_float(*f),
    }
}

impl Game {
    /// A character sheet: the name, then every field in declaration order; numbers with a range show it. Mirror of `sheet_text` in interp.py.
    pub fn sheet_text(&self, o: &Rc<Obj>) -> String {
        let sv = |v: &Value| -> String {
            match v {
                Value::List(l) => {
                    let l = l.borrow();
                    if l.is_empty() { "(nothing)".to_string() } else { l.iter().map(fmt).collect::<Vec<_>>().join(", ") }
                }
                Value::Set(s) => {
                    let k = s.borrow().keys();
                    if k.is_empty() { "(nothing)".to_string() } else { k.iter().map(fmt).collect::<Vec<_>>().join(", ") }
                }
                Value::Dict(d) => {
                    let d = d.borrow();
                    if d.iter().next().is_none() { "(nothing)".to_string() } else { d.iter().map(|(k, x)| format!("{}: {}", fmt(k), fmt(x))).collect::<Vec<_>>().join(", ") }
                }
                _ => fmt(v),
            }
        };
        let ranges = self.types.get(&*o.typ).map(|t| &t.ranges);
        let mut lines = vec![format!("== {} ({}) ==", o.show(), o.typ)];
        for (name, v) in o.fields.borrow().iter() {
            let n: &str = name;
            if n == "name" {
                continue;
            }
            if n == "knows" {
                if let Value::Set(s) = v {
                    if s.borrow().keys().is_empty() {
                        continue;
                    }
                }
            }
            let r = ranges.and_then(|r| r.get(n));
            let tail = match r {
                Some((lo, hi)) => format!("  ({}..{})", fmt_num(lo), fmt_num(hi)),
                None => String::new(),
            };
            lines.push(format!("{}: {}{}", n, sv(v), tail));
        }
        lines.join("\n")
    }

    pub fn new(cfg: Config, items: Vec<Item>) -> R<Game> {
        let mut rngs = HashMap::new();
        for n in ["director", "text", "dice", "player", "world"] {
            rngs.insert(n, LeyRandom::new(&format!("{}:{}", cfg.seed, n)));
        }
        let mut g = Game {
            cfg,
            chooser: Chooser::Random,
            echo: false,
            out: vec![],
            warnings: vec![],
            rngs,
            times: HashMap::new(),
            last: HashMap::new(),
            cd: HashMap::new(),
            sched: vec![],
            site_rngs: HashMap::new(),
            depth: 0,
            out_chars: 0,
            choice_log: vec![],
            sched_seq: 0,
            temp: vec![],
            rule_names: HashSet::new(),
            tick_no: 0,
            globals: HashMap::new(),
            gtypes: HashMap::new(),
            granges: HashMap::new(),
            enums: HashMap::new(),
            grammars: HashMap::new(),
            gram_last: HashMap::new(),
            gram_table: HashMap::new(),
            enum_vals: HashMap::new(),
            types: HashMap::new(),
            type_order: vec![],
            traits: HashMap::new(),
            instances: HashMap::new(),
            inst_order: vec![],
            relations: HashMap::new(),
            rel_ranges: HashMap::new(),
            events: HashMap::new(),
            fns: HashMap::new(),
            scenes: HashMap::new(),
            scene_order: vec![],
            rules: vec![],
            queue: vec![],
            played: HashSet::new(),
            visits: HashMap::new(),
            first_seen: HashSet::new(),
            sites: HashMap::new(),
            forced: None,
            finished: false,
            ending: None,
            stop: None,
            cost: 0,
            scene_count: 0,
            cur_scene: None,
            modifiers: vec![],
            eff: HashMap::new(),
            eff_dirty: true,
            raw: 0,
            prev: HashMap::new(),
            pending: vec![],
            settling: false,
            seq: HashMap::new(),
            in_call: false,
            hints: vec![],
            used_options: HashSet::new(),
            unlocked: vec![],
            hub_log: None,
            answer_queue: vec![],
            answers_log: vec![],
            live_ask: false,
            locked: vec![],
            restart: false,
            in_stats: false,
            pick_log: vec![],
            answer_marks: vec![],
            checkpoints: vec![],
            reload: None,
            picked_label: String::new(),
            picked_n: 0,
        };
        g.build(items).map_err(|s| match s {
            Sig::Err(e) => e,
            _ => LeyError::new("`return`, `continue` or `finish_game` cannot be used here", 0),
        })?;
        Ok(g)
    }

    // ------------------------------------------------------------ build
    fn build(&mut self, items: Vec<Item>) -> X<()> {
        self.check_names(&items)?;
        let mut rules = vec![];
        let mut scenes = vec![];
        let mut instances = vec![];
        let mut vars = vec![];
        let mut rels = vec![];
        let mut entities = vec![];
        for it in items {
            match it {
                Item::Grammar(g) => {
                    if !g.rules.iter().any(|r| r.name == "start") {
                        return err(format!("grammar `{}` needs a rule called `start`, which is what `{{{}}}` writes", g.name, g.name), g.line);
                    }
                    for r in &g.rules {
                        if let Some(t) = weight_table(&g.name, r)? {
                            self.gram_table.insert((g.name.clone(), r.name.clone()), t);
                        }
                    }
                    self.grammars.insert(g.name.clone(), g);
                }
                Item::Enum(e) => {
                    let e = Rc::new(e);
                    for v in &e.values {
                        self.enum_vals.insert(v.clone(), Value::Enum(e.name.as_str().into(), v.as_str().into()));
                    }
                    self.enums.insert(e.name.clone(), e);
                }
                Item::Record(r) => {
                    let ranges = ranges_of(&r.fields);
                    self.type_order.push(r.name.clone());
                    self.types.insert(
                        r.name.clone(),
                        TypeInfo {
                            kind: TypeKind::Record,
                            name: r.name.clone(),
                            parent: None,
                            trait_names: vec![],
                            fields: r.fields.iter().map(|f| (f.name.clone(), f.clone())).collect(),
                            triggers: vec![],
                            ranges,
                            fns: HashMap::new(),
                            flat: true,
                            decl: None,
                            rdecl_line: r.line,
                        },
                    );
                }
                Item::Trait(t) => {
                    self.traits.insert(t.name.clone(), t);
                }
                Item::Entity(e) => entities.push(e),
                Item::Relation(r) => rels.push(r),
                Item::Event(e) => {
                    self.events.insert(e.name.clone(), Rc::new(e));
                }
                Item::Fn(f) => {
                    self.fns.insert(f.name.clone(), f);
                }
                Item::Instance(i) => instances.push(i),
                Item::Var(v) => vars.push(v),
                Item::Rule(r) => rules.push(r),
                Item::Modifier(m) => self.modifiers.push(m),
                Item::Scene(s) => scenes.push(s),
                Item::Import(_) => {}
            }
        }
        for en in &entities {
            self.type_order.push(en.name.clone());
            self.types.insert(
                en.name.clone(),
                TypeInfo {
                    kind: TypeKind::Entity,
                    name: en.name.clone(),
                    parent: en.parent.clone(),
                    trait_names: en.traits.clone(),
                    fields: vec![],
                    triggers: vec![],
                    ranges: HashMap::new(),
                    fns: HashMap::new(),
                    flat: false,
                    decl: Some(en.clone()),
                    rdecl_line: en.line,
                },
            );
        }
        for name in self.type_order.clone() {
            if self.types[&name].kind == TypeKind::Entity {
                self.flatten(&name)?;
            }
        }
        for rel in rels {
            let default = match &rel.value {
                Some(v) => self.eval(v, &Frame::new())?,
                None => Value::Int(0),
            };
            if let Some(lo) = &rel.typ.lo {
                self.rel_ranges.insert(rel.name.clone(), (lo.clone(), rel.typ.hi.clone().unwrap()));
            }
            self.relations.insert(
                rel.name.clone(),
                Value::Relation(Rc::new(RelData {
                    name: rel.name.as_str().into(),
                    a: rel.a.as_str().into(),
                    b: rel.b.as_str().into(),
                    symmetric: rel.symmetric,
                    default,
                    data: Default::default(),
                })),
            );
        }
        self.modifiers.sort_by_key(|m| -m.priority);
        for inst in &instances {
            self.make_instance(inst)?;
        }
        for v in vars {
            let kind = match &v.typ {
                Some(t) if t.name == "int" || t.name == "double" => Some(t.name.clone()),
                _ => None,
            };
            if let Some(k) = &kind {
                self.gtypes.insert(v.name.clone(), k.clone());
                if let Some(t) = &v.typ {
                    if let Some(lo) = &t.lo {
                        self.granges.insert(v.name.clone(), (lo.clone(), t.hi.clone().unwrap()));
                    }
                }
            }
            let val = self.eval(&v.value, &Frame::new())?;
            let val = self.coerce_num(kind.as_deref(), val, &v.name, v.line)?;
            self.globals.insert(v.name.clone(), val);
        }
        for r in rules {
            self.rule_names.insert(r.name.clone());
            for tr in &r.triggers {
                self.rules.push(RuleEntry { prio: r.priority, tr: tr.clone(), name: r.name.clone() });
            }
        }
        for s in scenes {
            if self.scenes.contains_key(&s.name) {
                return err(format!("scene `{}` is defined twice", s.name), s.line);
            }
            self.scene_order.push(s.name.clone());
            if let Some(q) = &s.sequence {
                self.seq.entry(q.clone()).or_default().push(s.name.clone());
            }
            self.scenes.insert(s.name.clone(), s);
        }
        Ok(())
    }

    fn flatten(&mut self, name: &str) -> X<()> {
        if self.types[name].flat {
            return Ok(());
        }
        let d = self.types[name].decl.clone().unwrap();
        let mut fields: Vec<(String, FieldDecl)> = vec![];
        let mut triggers: Vec<Rc<Trigger>> = vec![];
        let mut ranges: HashMap<String, (Num, Num)> = HashMap::new();
        let mut fns: HashMap<String, Rc<FnDecl>> = HashMap::new();
        let put = |fields: &mut Vec<(String, FieldDecl)>, f: &FieldDecl| {
            if let Some(e) = fields.iter_mut().find(|(k, _)| *k == f.name) {
                e.1 = f.clone();
            } else {
                fields.push((f.name.clone(), f.clone()));
            }
        };
        if let Some(p) = &d.parent {
            if !self.types.contains_key(p) {
                return err(format!("`{}` is a kind of `{}`, which does not exist", name, p), d.line);
            }
            self.flatten(p)?;
            let pi = &self.types[p];
            for (_, f) in &pi.fields {
                put(&mut fields, f);
            }
            triggers.extend(pi.triggers.iter().cloned());
            ranges.extend(pi.ranges.clone());
            fns.extend(pi.fns.clone());
        }
        for tn in &d.traits {
            let t = match self.traits.get(tn) {
                Some(t) => t.clone(),
                None => return err(format!("`{}` has trait `{}`, which does not exist", name, tn), d.line),
            };
            for f in &t.fields {
                put(&mut fields, f);
            }
            ranges.extend(ranges_of(&t.fields));
            triggers.extend(t.triggers.iter().cloned());
            for f in &t.fns {
                fns.insert(f.name.clone(), f.clone());
            }
        }
        for f in &d.fields {
            put(&mut fields, f);
        }
        ranges.extend(ranges_of(&d.fields));
        triggers.extend(d.triggers.iter().cloned());
        for f in &d.fns {
            fns.insert(f.name.clone(), f.clone());
        }
        let info = self.types.get_mut(name).unwrap();
        info.fields = fields;
        info.triggers = triggers;
        info.ranges = ranges;
        info.fns = fns;
        info.flat = true;
        Ok(())
    }

    fn make_instance(&mut self, inst: &InstanceDecl) -> X<()> {
        if !self.types.contains_key(&inst.typ) {
            let h = self.hint(&inst.typ, &self.type_order.clone());
            return err(format!("unknown kind `{}`; {}", inst.typ, h), inst.line);
        }
        let fields: Vec<(String, FieldDecl)> = self.types[&inst.typ].fields.clone();
        let obj = Rc::new(Obj { typ: inst.typ.as_str().into(), ident: Some(inst.name.as_str().into()), fields: Default::default(), extra: Default::default() });
        let fr = Frame::with_self(obj.clone());
        for (fname, f) in &fields {
            let v = match &f.value {
                Some(e) => self.eval(e, &fr)?,
                None => Value::None,
            };
            obj.set(fname, v);
        }
        for (fname, expr) in &inst.values {
            if !fields.iter().any(|(k, _)| k == fname) {
                let names: Vec<String> = fields.iter().map(|(k, _)| k.clone()).collect();
                let h = self.hint(fname, &names);
                return err(format!("`{}` has no field `{}`; {}", inst.typ, fname, h), inst.line);
            }
            let v = self.eval(expr, &Frame::new())?;
            obj.set(fname, v);
        }
        if !obj.has("knows") {
            obj.set("knows", Value::Set(rf(Dict::new())));
        }
        self.instances.insert(inst.name.clone(), Value::Obj(obj.clone()));
        self.inst_order.push(obj);
        Ok(())
    }

    // ---------------------------------------------------------- helpers
    pub fn hint(&self, name: &str, pool: &[String]) -> String {
        let m = get_close_matches(name, pool, 3, 0.6);
        if m.is_empty() {
            "check the spelling".into()
        } else {
            format!("did you mean {}?", m.iter().map(|x| format!("`{}`", x)).collect::<Vec<_>>().join(" or "))
        }
    }

    pub fn warn(&mut self, code: &str, msg: String) {
        let key = (code.to_string(), msg);
        if let Some(e) = self.warnings.iter_mut().find(|(k, _)| *k == key) {
            e.1 += 1;
        } else {
            self.warnings.push((key, 1));
        }
    }

    pub fn say(&mut self, line: String) -> X<()> {
        self.out_chars += line.chars().count() as i64 + 1;
        if self.out_chars > self.cfg.output_chars {
            return err(
                format!(
                    "the game has printed more than {} characters; is something repeating? (raise `output_chars` under [limits] in ley.toml if this is intended)",
                    self.cfg.output_chars
                ),
                0,
            );
        }
        if self.echo {
            println!("{}", line);
        }
        self.out.push(line);
        Ok(())
    }

    pub fn is_a(&self, obj: &Obj, typename: &str) -> bool {
        let mut t: Option<String> = Some(obj.typ.to_string());
        while let Some(n) = t {
            if n == typename {
                return true;
            }
            t = self.types.get(&n).and_then(|i| i.parent.clone());
        }
        false
    }

    pub fn instances_of(&self, typename: &str) -> Vec<Value> {
        self.inst_order.iter().filter(|o| self.is_a(o, typename)).map(|o| Value::Obj(o.clone())).collect()
    }

    pub fn unit_ticks(&self, unit: &str) -> X<i64> {
        let known = |u: &str| u == "tick" || u == self.cfg.tick_name || self.cfg.units.iter().any(|(k, _)| k == u);
        let u = if unit.ends_with('s') && known(&unit[..unit.len() - 1]) { &unit[..unit.len() - 1] } else { unit };
        if u == "tick" || u == self.cfg.tick_name {
            return Ok(1);
        }
        if let Some((_, n)) = self.cfg.units.iter().find(|(k, _)| k == u) {
            return Ok(*n);
        }
        let mut pool: Vec<String> = self.cfg.units.iter().map(|(k, _)| k.clone()).collect();
        pool.push(self.cfg.tick_name.clone());
        err(
            format!(
                "unknown time unit `{}`; {} (units come from [time] in ley.toml, which is looked for in the project folder)",
                unit,
                self.hint(unit, &pool)
            ),
            0,
        )
    }

    pub fn unit_ticks_line(&self, unit: &str, line: usize) -> X<i64> {
        match self.unit_ticks(unit) {
            Err(Sig::Err(mut e)) => {
                e.line = line;
                Err(Sig::Err(e))
            }
            o => o,
        }
    }

    // --------------------------------------------------------- names
    pub fn lookup(&mut self, name: &str, fr: &Frame, line: usize) -> X<Value> {
        if let Some(v) = fr.get(name) {
            return Ok(v.clone());
        }
        if let Some(o) = &fr.self_obj {
            if let Some(v) = o.get(name) {
                return self.modded((o.id(), name.to_string()), v);
            }
        }
        if let Some(v) = self.globals.get(name) {
            let v = v.clone();
            return self.modded((0, name.to_string()), v);
        }
        if let Some(v) = self.enum_vals.get(name) {
            return Ok(v.clone());
        }
        if name == self.cfg.tick_name {
            return Ok(Value::Int(self.tick_no + self.cfg.start));
        }
        if let Some(v) = self.instances.get(name) {
            return Ok(v.clone());
        }
        if let Some(v) = self.relations.get(name) {
            return Ok(v.clone());
        }
        if let Some(t) = self.types.get(name) {
            if t.kind == TypeKind::Entity {
                return Ok(list_v(self.instances_of(name)));
            }
        }
        if self.grammars.contains_key(name) {
            return Ok(str_v(self.expand(name, "start", fr, line, 0)?));
        }
        if self.scenes.contains_key(name) {
            return Ok(Value::Happening("scene".into(), name.into()));
        }
        if self.events.contains_key(name) {
            return Ok(Value::Happening("event".into(), name.into()));
        }
        if self.rule_names.contains(name) {
            return Ok(Value::Happening("rule".into(), name.into()));
        }
        if self.types.contains_key(name) || self.fns.contains_key(name) || builtins::is_builtin(name) {
            return Ok(Value::Callable(name.into()));
        }
        let mut pool: Vec<String> = fr.locals.iter().map(|(k, _)| k.to_string()).collect();
        pool.extend(self.globals.keys().cloned());
        pool.extend(self.enum_vals.keys().cloned());
        pool.extend(self.instances.keys().cloned());
        pool.extend(builtins::BUILTIN_NAMES.iter().map(|s| s.to_string()));
        err(format!("I don't know the name `{}`; {}", name, self.hint(name, &pool)), line)
    }

    pub fn assign_name(&mut self, name: &str, value: Value, fr: &mut Frame, line: usize) -> X<()> {
        if fr.has(name) {
            fr.set(name, value);
        } else if fr.self_obj.as_ref().map(|o| o.has(name)).unwrap_or(false) {
            let o = fr.self_obj.clone().unwrap();
            self.set_field(&o, name, value, line)?;
        } else if self.globals.contains_key(name) {
            let kind = self.gtypes.get(name).cloned();
            let v = self.coerce_num(kind.as_deref(), value, name, line)?;
            if let (Some((lo, hi)), Some(x)) = (self.granges.get(name).cloned(), as_num(&v)) {
                if !matches!(v, Value::Bool(_)) && !(num_f(&lo) <= x && x <= num_f(&hi)) {
                    self.warn("T010", format!("{} went out of its range {}..{} (value {})", name, fmt_num(&lo), fmt_num(&hi), fmt(&v)));
                }
            }
            self.globals.insert(name.to_string(), v);
        } else if name == self.cfg.tick_name {
            return err(format!("`{}` is the game clock and moves by itself; use `takes` to make time pass", name), line);
        } else {
            let mut pool: Vec<String> = fr.locals.iter().map(|(k, _)| k.to_string()).collect();
            pool.extend(self.globals.keys().cloned());
            return err(
                format!(
                    "`{}` has not been created yet, so it cannot be changed here; {} If it is a new value, create it at the top of a file first, for example `{} = 0`",
                    name,
                    self.hint(name, &pool),
                    name
                ),
                line,
            );
        }
        Ok(())
    }

    fn check_names(&self, items: &[Item]) -> X<()> {
        let mut seen: HashMap<String, (&str, usize)> = HashMap::new();
        let mut reserved: HashMap<String, &str> = HashMap::new();
        reserved.insert(self.cfg.tick_name.clone(), "the game clock");
        reserved.insert("tick".into(), "the game clock");
        for b in builtins::BUILTIN_NAMES {
            reserved.entry(b.to_string()).or_insert("a built-in function");
        }
        let claim = |name: &str, kind: &'static str, line: usize, seen: &mut HashMap<String, (&'static str, usize)>| -> X<()> {
            if let Some(r) = reserved.get(name) {
                return err(format!("`{}` is already {}, so it cannot also be a {}. Pick another name, for example `my_{}` or `{}_total`", name, r, kind, name, name), line);
            }
            if let Some((pk, pl)) = seen.get(name) {
                return err(format!("`{}` is already a {} (line {}), so it cannot also be a {}. Pick another name", name, pk, pl, kind), line);
            }
            seen.insert(name.to_string(), (kind, line));
            Ok(())
        };
        let mut seen2: HashMap<String, (&'static str, usize)> = HashMap::new();
        let _ = &mut seen;
        for it in items {
            let (name, kind, line): (&str, &'static str, usize) = match it {
                Item::Scene(s) => (&s.name, "scene", s.line),
                Item::Event(e) => (&e.name, "event", e.line),
                Item::Rule(r) => (&r.name, "rule", r.line),
                Item::Entity(e) => (&e.name, "kind", e.line),
                Item::Trait(t) => (&t.name, "trait", t.line),
                Item::Record(r) => (&r.name, "record", r.line),
                Item::Enum(e) => (&e.name, "enum", e.line),
                Item::Fn(f) => (&f.name, "function", f.line),
                Item::Var(v) => (&v.name, "variable", v.line),
                Item::Instance(i) => (&i.name, "character or thing", i.line),
                Item::Relation(r) => (&r.name, "relation", r.line),
                Item::Grammar(g) => (&g.name, "grammar", g.line),
                _ => continue,
            };
            claim(name, kind, line, &mut seen2)?;
            if let Item::Enum(e) = it {
                for v in &e.values {
                    let k: &'static str = Box::leak(format!("value of enum {}", e.name).into_boxed_str());
                    claim(v, k, e.line, &mut seen2)?;
                }
            }
        }
        for it in items {
            if let Item::Grammar(g) = it {
                for r in &g.rules {
                    if let Some((k, l)) = seen2.get(r.name.as_str()) {
                        return err(format!("`{}` is a rule of grammar `{}` and also a {} (line {}). Pick another name for one of them", r.name, g.name, k, l), r.line);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn check_loop_name(&self, name: &str, line: usize) -> X<()> {
        if self.globals.contains_key(name)
            || self.instances.contains_key(name)
            || self.enum_vals.contains_key(name)
            || name == self.cfg.tick_name
            || builtins::is_builtin(name)
            || self.scenes.contains_key(name)
            || self.events.contains_key(name)
            || self.rule_names.contains(name)
            || self.types.contains_key(name)
            || self.fns.contains_key(name)
        {
            return err(format!("`{}` is already used for something else, so a loop cannot use it as its own name. Pick another name", name), line);
        }
        Ok(())
    }

    /// A whole number (`int`) never quietly holds 3.5, and a `double` always holds a double.
    pub fn coerce_num(&self, kind: Option<&str>, value: Value, name: &str, line: usize) -> X<Value> {
        match (&value, kind) {
            (Value::Bool(_), _) | (_, None) => Ok(value),
            (Value::Float(f) | Value::Pct(f), Some("int")) => {
                if *f == f.trunc() {
                    Ok(Value::Int(*f as i64))
                } else {
                    err(
                        format!(
                            "`{}` is a whole number (int) and cannot hold {}. Use `round(...)`, `floor(...)` or `ceil(...)`, or declare it as `double`",
                            name,
                            fmt_float(*f)
                        ),
                        line,
                    )
                }
            }
            (Value::Int(i), Some("double")) => Ok(Value::Float(*i as f64)),
            _ => Ok(value),
        }
    }

    pub fn set_field(&mut self, obj: &Rc<Obj>, name: &str, value: Value, line: usize) -> X<()> {
        if !obj.has(name) {
            let pool: Vec<String> = obj.fields.borrow().iter().map(|(k, _)| k.to_string()).collect();
            return err(format!("`{}` has no field `{}`; {}", obj.show(), name, self.hint(name, &pool)), line);
        }
        let mut value = value;
        let info = &self.types[&*obj.typ];
        let decl_kind = info.fields.iter().find(|(k, _)| k == name).and_then(|(_, d)| d.typ.as_ref()).map(|t| t.name.clone());
        if let Some(k) = decl_kind.as_deref() {
            if k == "int" || k == "double" {
                value = self.coerce_num(Some(k), value, name, line)?;
            }
        }
        let rng = self.types[&*obj.typ].ranges.get(name).cloned();
        if let (Some((lo, hi)), Some(x)) = (rng, as_num(&value)) {
            if !matches!(value, Value::Bool(_)) && !(num_f(&lo) <= x && x <= num_f(&hi)) {
                self.warn("T010", format!("{}.{} went out of its range {}..{} (value {})", obj.typ, name, fmt_num(&lo), fmt_num(&hi), fmt(&value)));
            }
        }
        obj.set(name, value);
        Ok(())
    }

    // ---------------------------------------------------------- modifiers
    pub fn modded(&mut self, key: (usize, String), base: Value) -> X<Value> {
        if (self.modifiers.is_empty() && self.temp.is_empty()) || self.raw > 0 {
            return Ok(base);
        }
        if self.eff_dirty {
            self.recompute_effects()?;
        }
        let ops = match self.eff.get(&key) {
            Some(o) if !o.is_empty() => o.clone(),
            _ => return Ok(base),
        };
        if !matches!(base, Value::Int(_) | Value::Float(_) | Value::Pct(_)) {
            return Ok(base);
        }
        let mut v = base.clone();
        for (op, val, pct) in ops {
            let cur = as_num(&v).unwrap();
            let isf = !matches!(v, Value::Int(_)) || !matches!(val, Value::Int(_));
            let nv = |x: f64| -> Value { if isf { Value::Float(x) } else { Value::Int(x as i64) } };
            let x = as_num(&val).unwrap_or(0.0);
            v = match op.as_str() {
                "=" => val.clone(),
                "+=" => if pct { Value::Float(cur * (1.0 + x)) } else { nv(cur + x) },
                "-=" => if pct { Value::Float(cur * (1.0 - x)) } else { nv(cur - x) },
                "*=" => nv(cur * x),
                "/=" => if x != 0.0 { Value::Float(cur / x) } else { v.clone() },
                _ => v.clone(),
            };
        }
        if let (Value::Int(_), Value::Float(f)) = (&base, &v) {
            v = Value::Int(round_half_away(*f));
        }
        Ok(v)
    }

    pub fn recompute_effects(&mut self) -> X<()> {
        self.eff_dirty = false;
        self.eff.clear();
        self.raw += 1;
        let r = self.recompute_inner();
        self.raw -= 1;
        r
    }

    fn recompute_inner(&mut self) -> X<()> {
        for m in self.modifiers.clone() {
            for c in &m.clauses {
                let items: Vec<Value> = if c.var.is_some() {
                    let v = self.eval(c.it.as_ref().unwrap(), &Frame::new())?;
                    iterate(&v).map_err(|_| LeyError::new("cannot loop over this", m.line))?
                } else {
                    vec![Value::None]
                };
                for item in items {
                    let mut fr = Frame::new();
                    if let Some(v) = &c.var {
                        fr.set(v, item);
                    }
                    let cond = self.eval(&c.cond, &fr)?;
                    if !truthy(&cond) {
                        continue;
                    }
                    for st in &c.body {
                        let t = &st.targets[0];
                        let key = match t {
                            Expr::Name(id, _) if self.globals.contains_key(id) => (0, id.clone()),
                            Expr::Attr(o, n, _) => {
                                let ov = self.eval(o, &fr)?;
                                match ov {
                                    Value::Obj(ob) if ob.has(n) => (ob.id(), n.clone()),
                                    _ => return err(format!("modifier `{}`: cannot change `.{}` here", m.name, n), st.line),
                                }
                            }
                            _ => return err(format!("modifier `{}` can only change a variable or a field", m.name), st.line),
                        };
                        let val = self.eval(&st.value, &fr)?;
                        let pct = matches!(val, Value::Pct(_));
                        self.eff.entry(key).or_default().push((st.op.clone(), val, pct));
                    }
                }
            }
        }
        let mut keep = vec![];
        for t in std::mem::take(&mut self.temp) {
            if let Some(e) = t.exp {
                if self.tick_no >= e {
                    continue;
                }
            }
            if t.done {
                continue;
            }
            self.eff.entry(t.key.clone()).or_default().push((t.op.clone(), t.val.clone(), t.pct));
            keep.push(t);
        }
        self.temp = keep;
        Ok(())
    }

    // ---------------------------------------------------------- eval
    pub fn eval(&mut self, n: &Expr, fr: &Frame) -> X<Value> {
        match n {
            Expr::Num(Num::I(i)) => Ok(Value::Int(*i)),
            Expr::Num(Num::F(f)) => Ok(Value::Float(*f)),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Pct(p) => Ok(Value::Pct(*p / 100.0)),
            Expr::PctOf(p, x, line) => {
                let v = self.eval(x, fr)?;
                match as_num(&v) {
                    Some(f) => Ok(Value::Float(f * *p / 100.0)),
                    None => err(format!("cannot take a percentage of {}", fmt(&v)), *line),
                }
            }
            Expr::Text(t) => Ok(str_v(self.render(t, fr)?)),
            Expr::Name(id, line) => self.lookup(id, fr, *line),
            Expr::Attr(o, name, line) => self.e_attr(o, name, *line, fr),
            Expr::Index(o, args, line) => self.e_index(o, args, *line, fr),
            Expr::Slice(o, lo, hi, line) => {
                let ov = self.eval(o, fr)?;
                let lo = match lo { Some(e) => Some(self.eval(e, fr)?), None => None };
                let hi = match hi { Some(e) => Some(self.eval(e, fr)?), None => None };
                slice_value(&ov, lo, hi, *line).map_err(Sig::Err)
            }
            Expr::Call(f, args, line) => self.e_call(f, args, *line, fr),
            Expr::Bin(op, l, r, line) => {
                let (lv, rv) = (self.eval(l, fr)?, self.eval(r, fr)?);
                Ok(binop(*op, &lv, &rv, *line)?)
            }
            Expr::Neg(x, line) => {
                let v = self.eval(x, fr)?;
                Ok(neg(&v, *line)?)
            }
            Expr::Not(x, _) => {
                let v = self.eval(x, fr)?;
                Ok(Value::Bool(!truthy(&v)))
            }
            Expr::And(l, r) => {
                let lv = self.eval(l, fr)?;
                if truthy(&lv) { self.eval(r, fr) } else { Ok(lv) }
            }
            Expr::Or(l, r) => {
                let lv = self.eval(l, fr)?;
                if truthy(&lv) { Ok(lv) } else { self.eval(r, fr) }
            }
            Expr::Compare(op, l, r, line) => {
                let (lv, rv) = (self.eval(l, fr)?, self.eval(r, fr)?);
                self.compare(op, &lv, &rv, *line)
            }
            Expr::List(items) => {
                let mut v = vec![];
                for x in items {
                    v.push(self.eval(x, fr)?);
                }
                Ok(list_v(v))
            }
            Expr::Tuple(items) => {
                let mut v = vec![];
                for x in items {
                    v.push(self.eval(x, fr)?);
                }
                Ok(tuple_v(v))
            }
            Expr::Map(pairs) => {
                let mut d = Dict::new();
                for (k, v) in pairs {
                    let kv = self.eval(k, fr)?;
                    let vv = self.eval(v, fr)?;
                    if d.insert(kv.clone(), vv).is_none() {
                        return err(format!("cannot use {} as a map key", fmt(&kv)), 0);
                    }
                }
                Ok(Value::Dict(rf(d)))
            }
            Expr::Set(items) => {
                let mut d = Dict::new();
                for x in items {
                    let v = self.eval(x, fr)?;
                    if d.insert(v.clone(), Value::None).is_none() {
                        return err(format!("cannot put {} in a set", fmt(&v)), 0);
                    }
                }
                Ok(Value::Set(rf(d)))
            }
            Expr::Range(lo, hi, line) => {
                let (l, h) = (self.eval(lo, fr)?, self.eval(hi, fr)?);
                let int = |v: &Value| match v {
                    Value::Int(i) => Some(*i),
                    Value::Bool(b) => Some(*b as i64),
                    _ => None,
                };
                match (int(&l), int(&h)) {
                    (Some(a), Some(b)) => Ok(Value::Range(a, b + 1)),
                    _ => err("a range like `1..5` needs whole numbers at both ends", *line),
                }
            }
            Expr::Ternary(cond, a, b) => {
                let c = self.eval(cond, fr)?;
                if truthy(&c) { self.eval(a, fr) } else { self.eval(b, fr) }
            }
            Expr::Coalesce(l, r) => match self.eval(l, fr) {
                Err(Sig::Err(e)) if e.missing => self.eval(r, fr),
                o => o,
            },
            Expr::Query(q) => {
                self.check_loop_name(&q.var, q.line)?;
                let src = self.eval(&q.src, fr)?;
                let items = self.source_items(&src, q.line)?;
                let mut out = vec![];
                let mut keys = if q.by.is_some() { Some(vec![]) } else { None };
                let total = items.len();
                for it in items {
                    let mut f2 = fr.clone();
                    f2.set(&q.var, it.clone());
                    let ok = match &q.wher {
                        None => true,
                        Some(w) => truthy(&self.eval(w, &f2)?),
                    };
                    if ok {
                        out.push(it);
                        if let Some(b) = &q.by {
                            let k = self.eval(b, &f2)?;
                            keys.as_mut().unwrap().push(k);
                        }
                    }
                }
                Ok(Value::QList(Rc::new(QList { items: out, total, keys })))
            }
            Expr::ListComp(c) => {
                self.check_loop_name(&c.var, c.line)?;
                let src = self.eval(&c.src, fr)?;
                let mut out = vec![];
                for it in self.source_items(&src, c.line)? {
                    let mut f2 = fr.clone();
                    f2.set(&c.var, it);
                    let ok = match &c.wher {
                        None => true,
                        Some(w) => truthy(&self.eval(w, &f2)?),
                    };
                    if ok {
                        out.push(self.eval(&c.expr, &f2)?);
                    }
                }
                Ok(list_v(out))
            }
        }
    }

    pub fn source_items(&self, v: &Value, line: usize) -> X<Vec<Value>> {
        match v {
            Value::Dict(d) => Ok(d.borrow().iter().map(|(k, x)| tuple_v(vec![k.clone(), x.clone()])).collect()),
            _ => iterate(v).map_err(|_| Sig::Err(LeyError::new(format!("cannot loop over {}", fmt(v)), line))),
        }
    }

    pub fn compare(&self, op: &str, l: &Value, r: &Value, line: usize) -> X<Value> {
        let bad = || Sig::Err(LeyError::new(format!("cannot compare {} with {}", fmt(l), fmt(r)), line));
        use std::cmp::Ordering::*;
        let b = match op {
            "==" => py_eq(l, r),
            "!=" => !py_eq(l, r),
            "in" => py_in(l, r).map_err(|_| bad())?,
            "not in" => !py_in(l, r).map_err(|_| bad())?,
            _ => {
                let o = py_cmp(l, r).map_err(|_| bad())?;
                match (op, o) {
                    (_, None) => false,
                    ("<", Some(x)) => x == Less,
                    ("<=", Some(x)) => x != Greater,
                    (">", Some(x)) => x == Greater,
                    (">=", Some(x)) => x != Less,
                    _ => false,
                }
            }
        };
        Ok(Value::Bool(b))
    }

    fn e_attr(&mut self, o: &Expr, name: &str, line: usize, fr: &Frame) -> X<Value> {
        let ov = self.eval(o, fr)?;
        match &ov {
            Value::Happening(k, n) => self.happening_attr(k, n, name, line),
            Value::Obj(ob) => {
                if let Some(v) = ob.get(name) {
                    return self.modded((ob.id(), name.to_string()), v);
                }
                if PRONOUN_ATTRS.contains(&name.to_lowercase().as_str()) {
                    return self.pronoun(ob, name, line);
                }
                let pool: Vec<String> = ob.fields.borrow().iter().map(|(k, _)| k.to_string()).collect();
                err(format!("`{}` has no field `{}`; {}", ob.show(), name, self.hint(name, &pool)), line)
            }
            _ => err(format!("cannot read `.{}` from {}", name, type_name(&ov)), line),
        }
    }

    fn happening_attr(&self, kind: &str, name: &str, attr: &str, line: usize) -> X<Value> {
        let k = (kind.chars().next().unwrap(), name.to_string());
        match attr {
            "times" => Ok(Value::Int(*self.times.get(&k).unwrap_or(&0))),
            "last" => Ok(Value::Int(self.last.get(&k).map(|l| l + self.cfg.start).unwrap_or(0))),
            "since" => Ok(Value::Int(self.last.get(&k).map(|l| self.tick_no - l).unwrap_or(self.tick_no))),
            "tags" if kind == "scene" => Ok(list_v(self.scenes[name].tags.iter().map(|t| str_v(t.as_str())).collect())),
            "name" => Ok(str_v(name)),
            _ => err(format!("`{}` has no `.{}`; try .times, .last or .since", name, attr), line),
        }
    }

    fn pronoun(&self, obj: &Rc<Obj>, attr: &str, line: usize) -> X<Value> {
        let raw = match obj.get("pronouns") {
            Some(Value::Str(s)) => s,
            _ => {
                return err(
                    format!(
                        "`{}` has no `pronouns` field, so `.{}` does not work. Add `pronouns: text = \"she/her\"` to the kind (or `\"he/him\"`, `\"they/them\"`, `\"it/its\"`)",
                        obj.show(),
                        attr
                    ),
                    line,
                )
            }
        };
        let (forms, plural) = parse_pronouns(&raw, line)?;
        let key = attr.to_lowercase();
        let out: String = match key.as_str() {
            "they" => forms[0].clone(),
            "them" => forms[1].clone(),
            "their" => forms[2].clone(),
            "theirs" => forms[3].clone(),
            "themself" => forms[4].clone(),
            "are" => if plural { "are" } else { "is" }.into(),
            "were" => if plural { "were" } else { "was" }.into(),
            "have" => if plural { "have" } else { "has" }.into(),
            "does" => if plural { "do" } else { "does" }.into(),
            _ => if plural { "" } else { "s" }.into(),
        };
        if attr.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
            let mut c = out.chars();
            Ok(str_v(match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }))
        } else {
            Ok(str_v(out))
        }
    }

    fn e_index(&mut self, o: &Expr, args: &[Expr], line: usize, fr: &Frame) -> X<Value> {
        let ov = self.eval(o, fr)?;
        let mut a = vec![];
        for x in args {
            a.push(self.eval(x, fr)?);
        }
        if let Value::Relation(r) = &ov {
            if a.len() != 2 {
                return err("a relation is read with two things, like `trust[a, b]`", line);
            }
            let key = r.key(&a[0], &a[1]);
            return Ok(r.data.borrow().get(&key).cloned().unwrap_or_else(|| r.default.clone()));
        }
        let k = if a.len() == 1 { a.pop().unwrap() } else { tuple_v(a) };
        index_value(&ov, &k, line)
    }
}

pub fn index_value(o: &Value, k: &Value, line: usize) -> X<Value> {
    let int_of = |v: &Value| match v {
        Value::Int(i) => Some(*i),
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    };
    let oob = |n: usize| missing(format!("position {} is outside this list (it has {} items)", fmt(k), n), line);
    let norm = |i: i64, n: usize| -> Option<usize> {
        let j = if i < 0 { i + n as i64 } else { i };
        if j >= 0 && (j as usize) < n { Some(j as usize) } else { None }
    };
    let cant = || err(format!("cannot look up {} here", fmt(k)), line);
    match o {
        Value::Dict(d) => match d.borrow().get(k) {
            Some(v) => Ok(v.clone()),
            None => {
                if hkey(k).is_none() {
                    return cant();
                }
                missing(format!("there is no key {} in this map; keys are {}", fmt(k), fmt(&list_v(d.borrow().keys()))), line)
            }
        },
        Value::List(_) | Value::QList(_) | Value::Tuple(_) => {
            let items = items_of(o).unwrap();
            match int_of(k) {
                Some(i) => match norm(i, items.len()) { Some(j) => Ok(items[j].clone()), None => oob(items.len()) },
                None => cant(),
            }
        }
        Value::Str(s) => {
            let cs: Vec<char> = s.chars().collect();
            match int_of(k) {
                Some(i) => match norm(i, cs.len()) { Some(j) => Ok(str_v(cs[j].to_string())), None => oob(cs.len()) },
                None => cant(),
            }
        }
        Value::Range(a, b) => match int_of(k) {
            Some(i) => { let n = (b - a).max(0) as usize; match norm(i, n) { Some(j) => Ok(Value::Int(a + j as i64)), None => oob(n) } }
            None => cant(),
        },
        Value::Grid(g) => {
            let g = g.borrow();
            if let Value::Tuple(t) = k {
                if let (Some(x), Some(y)) = (t.get(0).and_then(int_of), t.get(1).and_then(int_of)) {
                    if t.len() == 2 {
                        if x >= 0 && x < g.w && y >= 0 && y < g.h {
                            return Ok(g.cells[(y * g.w + x) as usize].clone());
                        }
                        return oob((g.w * g.h) as usize);
                    }
                }
            }
            cant()
        }
        _ => cant(),
    }
}

fn slice_value(o: &Value, lo: Option<Value>, hi: Option<Value>, line: usize) -> R<Value> {
    let n = len_of(o).ok_or_else(|| LeyError::new(format!("cannot slice {}", fmt(o)), line))? as i64;
    let conv = |v: Option<Value>, def: i64| -> R<i64> {
        match v {
            None => Ok(def),
            Some(Value::Int(i)) => Ok(if i < 0 { (i + n).max(0) } else { i.min(n) }),
            Some(_) => Err(LeyError::new("a slice needs whole numbers", line)),
        }
    };
    let (a, b) = (conv(lo, 0)?, conv(hi, n)?);
    let (a, b) = (a as usize, b.max(a) as usize);
    match o {
        Value::Str(s) => Ok(str_v(s.chars().skip(a).take(b - a).collect::<String>())),
        Value::Tuple(t) => Ok(tuple_v(t.iter().skip(a).take(b - a).cloned().collect())),
        Value::List(_) | Value::QList(_) => Ok(list_v(items_of(o).unwrap().into_iter().skip(a).take(b - a).collect())),
        _ => Err(LeyError::new(format!("cannot slice {}", fmt(o)), line)),
    }
}

fn ranges_of(fields: &[FieldDecl]) -> HashMap<String, (Num, Num)> {
    let mut m = HashMap::new();
    for f in fields {
        if let Some(t) = &f.typ {
            if let Some(lo) = &t.lo {
                m.insert(f.name.clone(), (lo.clone(), t.hi.clone().unwrap()));
            }
        }
    }
    m
}

pub const PRONOUN_ATTRS: &[&str] = &["they", "them", "their", "theirs", "themself", "are", "were", "have", "does", "s"];

pub fn parse_pronouns(raw: &str, line: usize) -> R<(Vec<String>, bool)> {
    let key = raw.trim().to_lowercase();
    let sets: [(&str, [&str; 5], bool); 4] = [
        ("she/her", ["she", "her", "her", "hers", "herself"], false),
        ("he/him", ["he", "him", "his", "his", "himself"], false),
        ("they/them", ["they", "them", "their", "theirs", "themself"], true),
        ("it/its", ["it", "it", "its", "its", "itself"], false),
    ];
    for (k, f, p) in sets.iter() {
        if *k == key {
            return Ok((f.iter().map(|s| s.to_string()).collect(), *p));
        }
    }
    let parts: Vec<&str> = key.split('/').collect();
    if parts.len() == 5 {
        return Ok((parts.iter().map(|s| s.to_string()).collect(), false));
    }
    if parts.len() == 6 && parts[5] == "plural" {
        return Ok((parts[..5].iter().map(|s| s.to_string()).collect(), true));
    }
    let pool: Vec<String> = sets.iter().map(|s| s.0.to_string()).collect();
    let close = get_close_matches(&key, &pool, 1, 0.6);
    let tip = if let Some(c) = close.first() { format!(" Did you mean `{}`?", c) } else { String::new() };
    Err(LeyError::new(
        format!(
            "I don't know the pronouns \"{}\".{} Use \"she/her\", \"he/him\", \"they/them\", \"it/its\", or all five forms like \"xe/xem/xyr/xyrs/xemself\"",
            raw, tip
        ),
        line,
    ))
}

fn pct_text(bp: i64) -> String {
    if bp % 100 == 0 {
        format!("{}", bp / 100)
    } else {
        format!("{}.{}", bp / 100, format!("{:02}", bp % 100).trim_end_matches('0'))
    }
}

/// Shares (out of 10000) for each alternative of a rule with weights, or None for a plain rule.
fn weight_table(gname: &str, r: &GrammarRule) -> X<Option<Vec<i64>>> {
    if r.weights.is_empty() {
        return Ok(None);
    }
    let given: i64 = r.weights.iter().flatten().sum();
    let free: Vec<usize> = (0..r.weights.len()).filter(|i| r.weights[*i].is_none()).collect();
    if given > 10000 {
        return err(format!("the weights in rule `{}` of grammar `{}` add up to {}%, which is more than 100%", r.name, gname, pct_text(given)), r.line);
    }
    if free.is_empty() && given != 10000 {
        return err(format!("the weights in rule `{}` of grammar `{}` add up to {}%. They must add up to 100%, or leave some alternatives without a weight to share the rest", r.name, gname, pct_text(given)), r.line);
    }
    let mut table: Vec<i64> = r.weights.iter().map(|w| w.unwrap_or(0)).collect();
    if !free.is_empty() {
        let rest = 10000 - given;
        let n = free.len() as i64;
        for (j, i) in free.iter().enumerate() {
            table[*i] = rest / n + if (j as i64) < rest % n { 1 } else { 0 };
        }
    }
    Ok(Some(table))
}
