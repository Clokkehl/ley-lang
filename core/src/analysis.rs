//! Static analysis: the scene graph (the branch map) and the linter's suggestions.
//! Port of proto/ley_proto/analysis.py; `ley graph` prints byte-identical JSON.
use crate::ast::*;
use crate::difflib::get_close_matches;
use crate::interp::{pyrepr_str, Frame, Game, TypeKind};
use crate::value::truthy;
use std::collections::BTreeSet;

// ---------------------------------------------------------------- JSON (Python's json.dumps(indent=2))
pub enum J {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

pub fn dumps(j: &J, level: usize, out: &mut String) {
    let pad = |n: usize| "  ".repeat(n);
    match j {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Int(i) => out.push_str(&i.to_string()),
        J::Str(s) => out.push_str(&crate::save::json_str(s)),
        J::Arr(v) if v.is_empty() => out.push_str("[]"),
        J::Arr(v) => {
            out.push_str("[\n");
            for (i, x) in v.iter().enumerate() {
                out.push_str(&pad(level + 1));
                dumps(x, level + 1, out);
                out.push_str(if i + 1 < v.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(level));
            out.push(']');
        }
        J::Obj(v) if v.is_empty() => out.push_str("{}"),
        J::Obj(v) => {
            out.push_str("{\n");
            for (i, (k, x)) in v.iter().enumerate() {
                out.push_str(&pad(level + 1));
                out.push_str(&crate::save::json_str(k));
                out.push_str(": ");
                dumps(x, level + 1, out);
                out.push_str(if i + 1 < v.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(level));
            out.push('}');
        }
    }
}

fn s(x: &str) -> J {
    J::Str(x.to_string())
}

#[derive(Clone)]
pub struct Warning {
    pub code: String,
    pub scene: Option<String>,
    pub line: usize,
    pub message: String,
}

pub struct Graph {
    pub nodes: Vec<J>,
    pub edges: Vec<J>,
    pub warnings: Vec<Warning>,
}

impl Graph {
    pub fn to_json(&self) -> J {
        let w = self
            .warnings
            .iter()
            .map(|w| {
                let mut o = vec![("code".to_string(), s(&w.code))];
                if let Some(sc) = &w.scene {
                    o.push(("scene".into(), s(sc)));
                }
                o.push(("line".into(), J::Int(w.line as i64)));
                o.push(("message".into(), s(&w.message)));
                J::Obj(o)
            })
            .collect();
        J::Obj(vec![
            ("nodes".into(), J::Arr(self.nodes.iter().map(clone_j).collect())),
            ("edges".into(), J::Arr(self.edges.iter().map(clone_j).collect())),
            ("warnings".into(), J::Arr(w)),
        ])
    }
}

fn clone_j(j: &J) -> J {
    match j {
        J::Null => J::Null,
        J::Bool(b) => J::Bool(*b),
        J::Int(i) => J::Int(*i),
        J::Str(x) => J::Str(x.clone()),
        J::Arr(v) => J::Arr(v.iter().map(clone_j).collect()),
        J::Obj(v) => J::Obj(v.iter().map(|(k, x)| (k.clone(), clone_j(x))).collect()),
    }
}

// ---------------------------------------------------------------- walking
/// Every statement, descending into blocks. The flag is true for statements directly in the starting block.
pub fn walk<'a>(stmts: &'a [Stmt], top: bool, out: &mut Vec<(&'a Stmt, bool)>) {
    for st in stmts {
        out.push((st, top));
        match st {
            Stmt::If { body, orelse, .. } => {
                walk(body, false, out);
                walk(orelse, false, out);
            }
            Stmt::ForEach { body, .. } | Stmt::Repeat { body, .. } | Stmt::While { body, .. } | Stmt::After { body, .. } => walk(body, false, out),
            Stmt::Match { arms, orelse, .. } => {
                for (_, b) in arms {
                    walk(b, false, out);
                }
                walk(orelse, false, out);
            }
            Stmt::Hub { options, .. } => {
                for o in options {
                    walk(&o.body, false, out);
                }
            }
            Stmt::FirstTime { body, orelse, .. } => {
                walk(body, false, out);
                walk(orelse, false, out);
            }
            _ => {}
        }
    }
}

fn walk_all(stmts: &[Stmt]) -> Vec<(&Stmt, bool)> {
    let mut v = Vec::new();
    walk(stmts, true, &mut v);
    v
}

pub fn visit_parts_pub<'a>(parts: &'a [Part], f: &mut dyn FnMut(&'a Expr)) {
    visit_parts(parts, f)
}

fn visit_parts<'a>(parts: &'a [Part], f: &mut dyn FnMut(&'a Expr)) {
    for p in parts {
        match p {
            Part::Lit(_) => {}
            Part::Interp(e) => visit(e, f),
            Part::Cond { branches, otherwise } => {
                for (c, ps) in branches {
                    visit(c, f);
                    visit_parts(ps, f);
                }
                if let Some(o) = otherwise {
                    visit_parts(o, f);
                }
            }
            Part::Variants { alts, .. } => {
                for a in alts {
                    visit_parts(a, f);
                }
            }
        }
    }
}

/// Every expression node under `e`, including `e` itself.
pub fn visit<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    f(e);
    match e {
        Expr::Text(t) => visit_parts(&t.parts, f),
        Expr::Bin(_, l, r, _) | Expr::Compare(_, l, r, _) | Expr::And(l, r) | Expr::Or(l, r) | Expr::Coalesce(l, r) => {
            visit(l, f);
            visit(r, f);
        }
        Expr::Neg(x, _) | Expr::Not(x, _) => visit(x, f),
        Expr::Range(a, b, _) => {
            visit(a, f);
            visit(b, f);
        }
        Expr::Ternary(c, a, b) => {
            visit(c, f);
            visit(a, f);
            visit(b, f);
        }
        Expr::Query(q) => {
            visit(&q.src, f);
            if let Some(w) = &q.wher {
                visit(w, f);
            }
            if let Some(b) = &q.by {
                visit(b, f);
            }
        }
        Expr::ListComp(c) => {
            visit(&c.expr, f);
            visit(&c.src, f);
            if let Some(w) = &c.wher {
                visit(w, f);
            }
        }
        Expr::Attr(o, _, _) => visit(o, f),
        Expr::Index(o, args, _) => {
            visit(o, f);
            for a in args {
                visit(a, f);
            }
        }
        Expr::Slice(o, lo, hi, _) => {
            visit(o, f);
            if let Some(x) = lo {
                visit(x, f);
            }
            if let Some(x) = hi {
                visit(x, f);
            }
        }
        Expr::Call(fun, args, _) => {
            visit(fun, f);
            for (_, a) in args {
                visit(a, f);
            }
        }
        Expr::List(v) | Expr::Tuple(v) | Expr::Set(v) => {
            for x in v {
                visit(x, f);
            }
        }
        Expr::Map(pairs) => {
            for (k, v) in pairs {
                visit(k, f);
                visit(v, f);
            }
        }
        _ => {}
    }
}

fn text_expr(t: &Rc<Text>) -> Expr {
    Expr::Text(t.clone())
}

use std::rc::Rc;

/// The expressions a single statement itself reads (not those in nested blocks).
fn stmt_exprs(st: &Stmt) -> Vec<Expr> {
    match st {
        Stmt::Narrate(t) | Stmt::Todo(t) => vec![text_expr(t)],
        Stmt::Assign(a) => {
            let mut out = vec![a.value.clone()];
            for t in &a.targets {
                match t {
                    Expr::Attr(o, _, _) => out.push((**o).clone()),
                    Expr::Index(o, args, _) => {
                        out.push((**o).clone());
                        out.extend(args.iter().cloned());
                    }
                    _ => {}
                }
            }
            if a.op != "=" {
                out.extend(a.targets.iter().cloned());
            }
            if let Some(u) = &a.until {
                out.push(u.clone());
            }
            out
        }
        Stmt::CallScene { args, .. } | Stmt::Fire { args, .. } | Stmt::Force { args, .. } => args.iter().map(|(_, e)| e.clone()).collect(),
        Stmt::If { cond, .. } => vec![cond.clone()],
        Stmt::ForEach { iter, wher, .. } => {
            let mut v = vec![iter.clone()];
            if let Some(w) = wher {
                v.push(w.clone());
            }
            v
        }
        Stmt::Repeat { count, .. } => vec![count.clone()],
        Stmt::While { cond, .. } => vec![cond.clone()],
        Stmt::GainItem { subject, item, .. } => vec![subject.clone(), item.clone()],
        Stmt::Match { subject, .. } => vec![subject.clone()],
        Stmt::Hub { options, .. } => {
            let mut v: Vec<Expr> = options.iter().map(|o| text_expr(&o.text)).collect();
            v.extend(options.iter().filter_map(|o| o.guard.clone()));
            v.extend(options.iter().filter_map(|o| o.needs.clone()));
            for o in options {
                if let Some(e) = &o.each {
                    v.push(e.iter.clone());
                    if let Some(w) = &e.wher {
                        v.push(w.clone());
                    }
                }
            }
            v
        }
        Stmt::Finish(Some(t)) => vec![text_expr(t)],
        Stmt::Return(Some(e)) => vec![e.clone()],
        Stmt::ExprStmt(e) => vec![e.clone()],
        _ => vec![],
    }
}

type Keys = BTreeSet<String>;

/// Keys a set of expressions reads: a global name, or `.field` for an attribute.
fn read_keys(nodes: &[Expr], locals: &Keys) -> Keys {
    let mut keys = Keys::new();
    for root in nodes {
        visit(root, &mut |n| match n {
            Expr::Name(id, _) if !locals.contains(id) => {
                keys.insert(id.clone());
            }
            Expr::Attr(_, name, _) => {
                keys.insert(format!(".{}", name));
            }
            _ => {}
        });
    }
    keys
}

fn write_keys(stmts: &[Stmt], locals: &Keys) -> Keys {
    let mut keys = Keys::new();
    let mut add = |t: &Expr, keys: &mut Keys| match t {
        Expr::Name(id, _) if !locals.contains(id) => {
            keys.insert(id.clone());
        }
        Expr::Attr(_, name, _) => {
            keys.insert(format!(".{}", name));
        }
        _ => {}
    };
    for (st, _) in walk_all(stmts) {
        if let Stmt::GainItem { subject, .. } = st {
            add(subject, &mut keys);
        }
        if let Stmt::Assign(a) = st {
            if a.is_let {
                continue;
            }
            for t in &a.targets {
                let mut t = t;
                while let Expr::Index(o, _, _) = t {
                    t = o;
                }
                add(t, &mut keys);
            }
        }
    }
    keys
}

fn ends_cleanly(body: &[Stmt]) -> bool {
    walk_all(body).iter().any(|(st, _)| matches!(st, Stmt::Hub { repeating: true, .. } | Stmt::Continue | Stmt::Return(_) | Stmt::Finish(_) | Stmt::Force { .. }))
}

fn sorted_json(k: &Keys) -> J {
    J::Arr(k.iter().map(|x| s(x)).collect())
}

fn edge(edges: &mut Vec<J>, a: &str, b: &str, kind: &str, extra: Vec<(&str, J)>) {
    let mut o = vec![("from".to_string(), s(a)), ("to".to_string(), s(b)), ("kind".to_string(), s(kind))];
    for (k, v) in extra {
        o.push((k.to_string(), v));
    }
    edges.push(J::Obj(o));
}

fn sim_entry<'a>(v: &'a mut Vec<(String, Keys)>, key: &str) -> &'a mut Keys {
    if let Some(i) = v.iter().position(|(k, _)| k == key) {
        &mut v[i].1
    } else {
        v.push((key.to_string(), Keys::new()));
        &mut v.last_mut().unwrap().1
    }
}

pub fn build_graph(g: &mut Game) -> Graph {
    let (mut nodes, mut edges, mut warnings) = (Vec::new(), Vec::new(), Vec::new());
    let mut handlers: Vec<(String, Vec<String>)> = Vec::new();
    for r in &g.rules {
        if r.tr.kind == TrigKind::On {
            let key = r.tr.event.clone();
            let h = format!("rule:{}", r.name);
            if let Some(e) = handlers.iter_mut().find(|e| e.0 == key) {
                e.1.push(h);
            } else {
                handlers.push((key, vec![h]));
            }
        }
    }
    let mut sim_writes: Vec<(String, Keys)> = Vec::new();
    for r in &g.rules {
        let mut loc = Keys::new();
        if let Some(v) = &r.tr.each_var {
            loc.insert(v.clone());
        }
        loc.extend(r.tr.event_params.iter().cloned());
        let w = write_keys(&r.tr.body, &loc);
        sim_entry(&mut sim_writes, &format!("rule:{}", r.name)).extend(w);
        nodes.push(J::Obj(vec![("id".into(), s(&format!("rule:{}", r.name))), ("kind".into(), s("rule")), ("name".into(), s(&r.name)), ("priority".into(), J::Int(r.prio))]));
    }
    for tname in &g.type_order {
        let info = &g.types[tname];
        if info.kind == TypeKind::Entity {
            for tr in &info.triggers {
                let w = write_keys(&tr.body, &Keys::new());
                sim_entry(&mut sim_writes, &format!("type:{}", tname)).extend(w);
            }
        }
    }
    let all_written: Keys = sim_writes.iter().flat_map(|(_, k)| k.iter().cloned()).collect();
    let _ = all_written;

    let mut scene_writes: Vec<Keys> = Vec::new();
    let mut when_reads: Vec<Keys> = Vec::new();
    let mut called: BTreeSet<String> = BTreeSet::new();
    let order = g.scene_order.clone();
    for name in &order {
        let sc = g.scenes[name].clone();
        let params: Keys = sc.params.iter().cloned().collect();
        let body = walk_all(&sc.body);
        let w = write_keys(&sc.body, &params);
        let mut r = Keys::new();
        for (st, _) in &body {
            r.extend(read_keys(&stmt_exprs(st), &params));
        }
        let cond = sc.when.as_ref().or(sc.whenever.as_ref());
        when_reads.push(match cond {
            Some(c) => read_keys(&[c.clone()], &params),
            None => Keys::new(),
        });
        let call_only = sc.when.is_none() && sc.whenever.is_none() && sc.on_event.is_none() && sc.sequence.is_none();
        let trigger = if sc.whenever.is_some() {
            s("whenever")
        } else if let Some(ev) = &sc.on_event {
            s(&format!("event:{}", ev))
        } else {
            J::Null
        };
        nodes.push(J::Obj(vec![
            ("id".into(), s(&format!("scene:{}", name))),
            ("kind".into(), s("scene")),
            ("name".into(), s(name)),
            ("file".into(), s(&sc.file)),
            ("line".into(), J::Int(sc.line as i64)),
            ("priority".into(), J::Int(sc.priority)),
            ("once".into(), J::Bool(sc.once)),
            ("call_only".into(), J::Bool(call_only)),
            ("trigger".into(), trigger),
            ("has_hub".into(), J::Bool(body.iter().any(|(st, _)| matches!(st, Stmt::Hub { repeating: true, .. })))),
            ("ends_game".into(), J::Bool(body.iter().any(|(st, _)| matches!(st, Stmt::Finish(_))))),
        ]));
        let from = format!("scene:{}", name);
        for (st, top) in &body {
            match st {
                Stmt::CallScene { name: callee, .. } => {
                    called.insert(callee.clone());
                    edge(&mut edges, &from, &format!("scene:{}", callee), "call", vec![("certainty", s(if *top { "definite" } else { "possible" }))]);
                }
                Stmt::Force { name: callee, .. } => {
                    called.insert(callee.clone());
                    edge(&mut edges, &from, &format!("scene:{}", callee), "force", vec![("certainty", s("possible"))]);
                }
                Stmt::Fire { name: ev, .. } => {
                    if let Some((_, hs)) = handlers.iter().find(|(k, _)| k == ev) {
                        for h in hs {
                            edge(&mut edges, &from, h, "fire", vec![("event", s(ev))]);
                        }
                    }
                    for other in &order {
                        if g.scenes[other].on_event.as_deref() == Some(ev.as_str()) {
                            edge(&mut edges, &from, &format!("scene:{}", other), "fire", vec![("event", s(ev))]);
                        }
                    }
                }
                _ => {}
            }
        }
        for key in &w {
            edge(&mut edges, &from, &format!("var:{}", key), "writes", vec![]);
        }
        for key in &r {
            if g.globals.contains_key(key) {
                edge(&mut edges, &format!("var:{}", key), &from, "reads", vec![]);
            }
        }
        scene_writes.push(w);
        if !ends_cleanly(&sc.body) && sc.when.is_some() && sc.sequence.is_none() {
            warnings.push(Warning {
                code: "F007".into(),
                scene: Some(name.clone()),
                line: sc.line,
                message: format!("scene `{}` has no hub, `continue`, `return` or `finish_game`; it would be treated as `continue`", name),
            });
        }
        warnings.extend(lint_scene(g, name, &sc));
    }

    for (rname, keys) in &sim_writes {
        for key in keys {
            edge(&mut edges, rname, &format!("var:{}", key), "writes", vec![]);
        }
    }

    // unlock edges: A writes something that B's `when` reads
    let time_keys = |k: &Keys| -> Keys { k.iter().filter(|x| *x != "tick" && *x != "elapsed").cloned().collect() };
    for (bi, b) in order.iter().enumerate() {
        let reads = &when_reads[bi];
        for (ai, a) in order.iter().enumerate() {
            if ai == bi {
                continue;
            }
            let hit: Keys = scene_writes[ai].intersection(reads).cloned().collect();
            let hit = time_keys(&hit);
            if !hit.is_empty() {
                edge(&mut edges, &format!("scene:{}", a), &format!("scene:{}", b), "unlock", vec![("via", sorted_json(&hit))]);
            }
        }
        for (rn, keys) in &sim_writes {
            let hit: Keys = keys.intersection(reads).cloned().collect();
            let hit = time_keys(&hit);
            if !hit.is_empty() {
                edge(&mut edges, rn, &format!("scene:{}", b), "unlock", vec![("via", sorted_json(&hit))]);
            }
        }
    }

    // warnings
    for (bi, name) in order.iter().enumerate() {
        let sc = g.scenes[name].clone();
        if sc.when.is_none() && sc.whenever.is_none() && sc.on_event.is_none() && sc.sequence.is_none() && !called.contains(name) {
            warnings.push(Warning {
                code: "F001".into(),
                scene: Some(name.clone()),
                line: sc.line,
                message: format!("scene `{}` has no `when` and nothing calls it, so it can never play", name),
            });
        }
        if let Some(when) = &sc.when {
            let reads = time_keys(&when_reads[bi]);
            let written = |k: &String| scene_writes.iter().any(|w| w.contains(k)) || sim_writes.iter().any(|(_, w)| w.contains(k));
            let never: Keys = reads.iter().filter(|k| g.globals.contains_key(*k) && !written(k) && *k != "tick").cloned().collect();
            if !never.is_empty() && never.len() == reads.len() && !when_reads[bi].contains("tick") {
                let st = match g.eval(when, &Frame::new()) {
                    Ok(v) => Some(truthy(&v)),
                    Err(_) => None,
                };
                if st == Some(false) {
                    let listed = never.iter().map(|k| pyrepr_str(k)).collect::<Vec<_>>().join(", ");
                    warnings.push(Warning {
                        code: "F002".into(),
                        scene: Some(name.clone()),
                        line: sc.line,
                        message: format!("`when` of `{}` is false at the start and nothing ever changes [{}]", name, listed),
                    });
                }
            }
        }
    }
    Graph { nodes, edges, warnings }
}

// ---------------------------------------------------------------- suggestions and small lints
fn plus_one(st: &Stmt) -> bool {
    match st {
        Stmt::Assign(a) => {
            a.op == "+=" && a.targets.len() == 1 && matches!(&a.value, Expr::Num(Num::I(1))) || (a.op == "+=" && a.targets.len() == 1 && matches!(&a.value, Expr::Num(Num::F(f)) if *f == 1.0))
        }
        _ => false,
    }
}

fn target_key(ts: &[Expr]) -> Option<(u8, String, String)> {
    if ts.len() != 1 {
        return None;
    }
    match &ts[0] {
        Expr::Name(id, _) => Some((0, id.clone(), String::new())),
        Expr::Attr(o, name, _) => match &**o {
            Expr::Name(id, _) => Some((1, id.clone(), name.clone())),
            _ => None,
        },
        _ => None,
    }
}

/// The line Python's `getattr(st, "line", 0)` would give (statements that carry none give 0).
fn stmt_line(st: &Stmt) -> usize {
    match st {
        Stmt::If { line, .. } | Stmt::ForEach { line, .. } | Stmt::Hub { line, .. } | Stmt::After { line, .. } | Stmt::GainItem { line, .. } => *line,
        Stmt::Repeat { line, .. } | Stmt::While { line, .. } | Stmt::CallScene { line, .. } | Stmt::Fire { line, .. } | Stmt::Force { line, .. } => *line,
        Stmt::Takes { line, .. } => *line,
        Stmt::Assign(a) => a.line,
        Stmt::Todo(t) => t.line,
        Stmt::Stop(l) | Stmt::Skip(l) => *l,
        _ => 0,
    }
}

pub fn lint_scene(g: &Game, name: &str, sc: &SceneDecl) -> Vec<Warning> {
    let mut out: Vec<Warning> = Vec::new();
    let mut known: Vec<String> = g.scenes.values().flat_map(|s| s.tags.iter().cloned()).collect::<BTreeSet<_>>().into_iter().collect();
    known.sort();
    let mk = |code: &str, line: usize, msg: String| Warning { code: code.into(), scene: Some(name.to_string()), line, message: msg };
    let all = walk_all(&sc.body);
    for (st, _) in &all {
        let ln = if stmt_line(st) != 0 { stmt_line(st) } else { sc.line };
        if let Stmt::Narrate(t) = st {
            for w in t.parts.windows(2) {
                if let (Part::Lit(s), Part::Interp(_)) = (&w[0], &w[1]) {
                    if s.ends_with(' ') {
                        let word = s.trim_end_matches(' ').rsplit(' ').next().unwrap_or("");
                        if word.eq_ignore_ascii_case("a") || word.eq_ignore_ascii_case("an") {
                            let l = if t.line != 0 { t.line } else { sc.line };
                            out.push(mk("S005", l, format!("this text writes \"{}\" in front of a {{...}} value, but the right one depends on the word that gets inserted. Write `{{article(...)}}` instead, which picks a or an for you", word)));
                        }
                    }
                }
            }
        }
        let mut counting = false;
        if let Stmt::ForEach { body, .. } = st {
            if body.len() == 1 {
                let inner: &[Stmt] = match &body[0] {
                    Stmt::If { body: ib, orelse, .. } if orelse.is_empty() => ib,
                    _ => body,
                };
                if inner.len() == 1 && plus_one(&inner[0]) {
                    counting = true;
                    out.push(mk("S002", ln, "this loop only counts. You can write it as `count(n in ... where ...)` and drop the loop".into()));
                }
            }
        }
        if !counting {
            if let Stmt::ForEach { names, wher: None, body, .. } = st {
                if body.len() == 1 {
                    if let Stmt::If { orelse, .. } = &body[0] {
                        if orelse.is_empty() {
                            out.push(mk(
                                "S001",
                                ln,
                                format!("this loop only does something when a condition is true. You can write it as `for each {} in ... where <condition>` and drop the `if`", names.join(", ")),
                            ));
                        }
                    }
                }
            }
        }
        if let Stmt::If { cond, body, orelse, unless, .. } = st {
            if !*unless && orelse.is_empty() && matches!(cond, Expr::Not(..)) {
                out.push(mk("S004", ln, "`if not ...` reads better as `unless ...`".into()));
            }
            if body.len() == 1 && orelse.len() == 1 {
                if let (Stmt::Assign(a), Stmt::Assign(b)) = (&body[0], &orelse[0]) {
                    if a.op == "=" && b.op == "=" {
                        let ka = target_key(&a.targets);
                        if ka.is_some() && ka == target_key(&b.targets) {
                            out.push(mk("S003", ln, "both branches set the same thing. You can write it on one line: `x = <a> if <condition> else <b>`".into()));
                        }
                    }
                }
            }
        }
    }
    {
        let mut openings: Vec<(String, usize, usize)> = Vec::new();
        for (st, _) in &all {
            if let Stmt::Narrate(t) = st {
                let ln = if t.line != 0 { t.line } else { sc.line };
                let n_var = t.parts.iter().filter(|p| matches!(p, Part::Variants { .. })).count();
                if n_var >= 3 {
                    out.push(mk("S006", ln, format!("this text has {} {{a|b}} choices. Writing it as a `grammar` keeps the alternatives in one place, and a grammar never gives the same pick twice in a row", n_var)));
                }
                let flat: String = t.parts.iter().map(|p| match p { Part::Lit(s) => s.as_str(), Part::Interp(_) => "#", _ => "" }).collect::<String>().to_lowercase();
                let words: Vec<&str> = flat.split_whitespace().collect();
                if words.len() >= 4 {
                    let key = words[..3].join(" ");
                    if let Some(e) = openings.iter_mut().find(|e| e.0 == key) {
                        e.2 += 1;
                    } else {
                        openings.push((key, ln, 1));
                    }
                }
            }
        }
        for (key, ln, n) in openings {
            if n >= 3 {
                out.push(mk("S006", ln, format!("{} lines in this scene start with \"{} ...\". If they are variations on one idea, write it once as a `grammar` and let the game pick", n, key)));
            }
        }
    }
    for (st, _) in &all {
        let ln = if stmt_line(st) != 0 { stmt_line(st) } else { sc.line };
        let mut tags: Vec<String> = Vec::new();
        for root in stmt_exprs(st) {
            visit(&root, &mut |n| {
                if let Expr::Call(f, args, _) = n {
                    if let (Expr::Name(fname, _), Some((_, Expr::Text(t)))) = (&**f, args.first()) {
                        if fname == "scenes" && t.parts.iter().all(|p| matches!(p, Part::Lit(_))) {
                            tags.push(t.parts.iter().map(|p| if let Part::Lit(x) = p { x.as_str() } else { "" }).collect());
                        }
                    }
                }
            });
        }
        for tag in tags {
            if !known.contains(&tag) {
                let close = get_close_matches(&tag, &known, 1, 0.6);
                let tip = close.first().map(|c| format!(" Did you mean \"{}\"?", c)).unwrap_or_default();
                out.push(mk("T020", ln, format!("no scene has the tag \"{}\".{}", tag, tip)));
            }
        }
    }
    out
}
