//! The runtime, part 2: statements, scenes, rules and the game loop.
use crate::ast::*;
use crate::builtins;
use crate::interp::*;
use crate::rng::LeyRandom;
use crate::value::*;
use crate::LeyError;
use std::collections::HashMap;
use std::rc::Rc;

fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

pub fn site_repr(parts: &[SiteBit]) -> String {
    let inner: Vec<String> = parts
        .iter()
        .map(|p| match p {
            SiteBit::S(s) => pyrepr_str(s),
            SiteBit::I(i) => i.to_string(),
        })
        .collect();
    if inner.len() == 1 { format!("({},)", inner[0]) } else { format!("({})", inner.join(", ")) }
}

pub enum SiteBit<'a> {
    S(&'a str),
    I(i64),
}

pub enum WRef {
    Trig(Rc<Trigger>),
    Scene(Rc<SceneDecl>),
}

impl Game {
    // ---------------------------------------------------------- text
    /// Write one piece of text from a grammar: pick an alternative of `rule` (never the one used last time, when there is a
    /// choice) and fill in any rule it mentions. Mirror of `expand` in interp.py.
    pub fn expand(&mut self, gname: &str, rule: &str, fr: &Frame, line: usize, depth: usize) -> X<String> {
        if depth > 30 {
            return err(format!("grammar `{}` goes too deep at rule `{}`: does a rule use itself with no way out?", gname, rule), line);
        }
        let g = self.grammars[gname].clone();
        let r = g.rules.iter().find(|r| r.name == rule).unwrap();
        let n = r.alts.len();
        let key = (gname.to_string(), rule.to_string());
        let last = self.gram_last.get(&key).copied();
        let table = self.gram_table.get(&key).cloned();
        let k = if let Some(t) = table {
            let mut roll = self.rngs.get_mut("text").unwrap().below(10000) as i64;
            let mut k = 0;
            while roll >= t[k] {
                roll -= t[k];
                k += 1;
            }
            k
        } else if n > 1 && last.is_some() {
            let mut k = self.rngs.get_mut("text").unwrap().below((n - 1) as u64) as usize;
            if k >= last.unwrap() {
                k += 1;
            }
            k
        } else {
            self.rngs.get_mut("text").unwrap().below(n as u64) as usize
        };
        self.gram_last.insert(key, k);
        let alt = r.alts[k].clone();
        let mut found: std::collections::HashSet<String> = std::collections::HashSet::new();
        crate::analysis::visit_parts_pub(&alt.parts, &mut |e| {
            if let Expr::Name(id, _) = e {
                if g.rules.iter().any(|x| x.name == *id) {
                    found.insert(id.clone());
                }
            }
        });
        let mut loc: Vec<(Rc<str>, Value)> = fr.locals.clone();
        for x in &g.rules {
            if found.contains(&x.name) {
                let v = str_v(self.expand(gname, &x.name, fr, line, depth + 1)?);
                loc.retain(|(k, _)| &**k != x.name.as_str());
                loc.push((x.name.as_str().into(), v));
            }
        }
        let nf = Frame { locals: loc, self_obj: fr.self_obj.clone(), lets: vec![] };
        self.render(&alt, &nf)
    }

    pub fn render(&mut self, t: &Text, fr: &Frame) -> X<String> {
        let mut out = String::new();
        self.render_parts(&t.parts, fr, &mut out)?;
        Ok(out)
    }

    fn render_parts(&mut self, parts: &[Part], fr: &Frame, out: &mut String) -> X<()> {
        for p in parts {
            match p {
                Part::Lit(s) => out.push_str(s),
                Part::Interp(e) => {
                    let v = self.eval(e, fr)?;
                    out.push_str(&fmt(&v));
                }
                Part::Cond { branches, otherwise } => {
                    let mut done = false;
                    for (c, ps) in branches {
                        let v = self.eval(c, fr)?;
                        if truthy(&v) {
                            self.render_parts(ps, fr, out)?;
                            done = true;
                            break;
                        }
                    }
                    if !done {
                        if let Some(o) = otherwise {
                            self.render_parts(o, fr, out)?;
                        }
                    }
                }
                Part::Variants { mode, alts, site } => {
                    let n = alts.len() as u64;
                    let k = match mode {
                        VMode::Random => self.rngs.get_mut("text").unwrap().below(n) as usize,
                        VMode::Cycle => {
                            let k = match self.sites.get(site) { Some(k) => k + 1, None => 0 } % alts.len();
                            self.sites.insert(*site, k);
                            k
                        }
                        VMode::Once => {
                            let k = if self.sites.contains_key(site) { 1 } else { 0 };
                            self.sites.insert(*site, k);
                            k
                        }
                        VMode::Stick => {
                            if !self.sites.contains_key(site) {
                                let k = self.rngs.get_mut("text").unwrap().below(n) as usize;
                                self.sites.insert(*site, k);
                            }
                            self.sites[site]
                        }
                    };
                    self.render_parts(&alts[k], fr, out)?;
                }
            }
        }
        Ok(())
    }

    // ---------------------------------------------------------- calls
    pub fn e_call(&mut self, f: &Expr, args: &[(Option<String>, Expr)], line: usize, fr: &Frame) -> X<Value> {
        let mut pos = vec![];
        let mut named: Vec<(String, Value)> = vec![];
        for (nm, a) in args {
            let v = self.eval(a, fr)?;
            match nm {
                None => pos.push(v),
                Some(n) => {
                    if let Some(e) = named.iter_mut().find(|(k, _)| k == n) {
                        e.1 = v;
                    } else {
                        named.push((n.clone(), v));
                    }
                }
            }
        }
        match f {
            Expr::Attr(oe, name, _) => {
                let o = self.eval(oe, fr)?;
                if let Value::Obj(ob) = &o {
                    let mut func = self.types[&*ob.typ].fns.get(name).cloned();
                    if func.is_none() {
                        for tn in ob.extra.borrow().iter() {
                            if let Some(x) = self.traits[tn].fns.iter().find(|x| &x.name == name) {
                                func = Some(x.clone());
                                break;
                            }
                        }
                    }
                    return match func {
                        Some(fnd) => self.call_fn(&fnd, pos, named, Frame::with_self(ob.clone()), line),
                        None => err(format!("`{}` has no function `{}`", ob.show(), name), line),
                    };
                }
                builtins::call_method(self, &o, name, &pos, &named, line)
            }
            Expr::Name(id, _) => {
                if fr.has(id) || fr.self_obj.as_ref().map(|o| o.has(id)).unwrap_or(false) || self.globals.contains_key(id) {
                    return err(format!("`{}` is a value, not a function", id), line);
                }
                if let Some(fnd) = self.fns.get(id).cloned() {
                    return self.call_fn(&fnd, pos, named, Frame::new(), line);
                }
                if self.types.get(id).map(|t| t.kind == TypeKind::Record).unwrap_or(false) {
                    return self.make_record(id, pos, named, line);
                }
                if builtins::is_builtin(id) {
                    return builtins::call_builtin(self, id, &pos, &named, line);
                }
                self.lookup(id, fr, line)?;
                err("this cannot be called like a function", line)
            }
            _ => err("this cannot be called like a function", line),
        }
    }

    fn make_record(&mut self, name: &str, pos: Vec<Value>, named: Vec<(String, Value)>, line: usize) -> X<Value> {
        let flist: Vec<FieldDecl> = self.types[name].fields.iter().map(|(_, f)| f.clone()).collect();
        let obj = Rc::new(Obj { typ: name.into(), ident: None, fields: Default::default(), extra: Default::default() });
        for (i, f) in flist.iter().enumerate() {
            let v = if i < pos.len() {
                pos[i].clone()
            } else if let Some((_, v)) = named.iter().find(|(k, _)| *k == f.name) {
                v.clone()
            } else if let Some(e) = &f.value {
                self.eval(e, &Frame::new())?
            } else {
                return err(format!("`{}(...)` needs a value for `{}`", name, f.name), line);
            };
            obj.set(&f.name, v);
        }
        Ok(Value::Obj(obj))
    }

    pub fn call_fn(&mut self, f: &Rc<FnDecl>, pos: Vec<Value>, named: Vec<(String, Value)>, mut fr: Frame, line: usize) -> X<Value> {
        let names = &f.params;
        if pos.len() > names.len() {
            return err(format!("`{}` takes {} values but was given {}", f.name, names.len(), pos.len()), line);
        }
        for (nm, v) in names.iter().zip(pos) {
            fr.set(nm, v);
        }
        for (nm, v) in named {
            if !names.contains(&nm) {
                return err(format!("`{}` has no parameter `{}`; {}", f.name, nm, self.hint(&nm, names)), line);
            }
            fr.set(&nm, v);
        }
        for nm in names {
            if !fr.has(nm) {
                match f.defaults.iter().find(|(n, _)| n == nm) {
                    Some((_, e)) => {
                        let v = self.eval(e, &mut fr)?;
                        fr.set(nm, v);
                    }
                    None => return err(format!("`{}` needs a value for `{}`", f.name, nm), line),
                }
            }
        }
        self.depth += 1;
        if self.depth > self.cfg.call_depth {
            self.depth = 0;
            return err(
                format!(
                    "`{}` calls itself too deeply ({} levels; a game that really needs more can raise `call_depth` under [limits] in ley.toml)",
                    f.name, self.cfg.call_depth
                ),
                line,
            );
        }
        let r = self.exec_block(&f.body, &mut fr);
        self.depth = (self.depth - 1).max(0);
        match r {
            Ok(()) => Ok(Value::None),
            Err(Sig::Return(v)) => Ok(v),
            Err(e) => Err(e),
        }
    }

    // ---------------------------------------------------------- exec
    pub fn exec_block(&mut self, stmts: &Block, fr: &mut Frame) -> X<()> {
        for s in stmts.iter() {
            self.eff_dirty = true;
            match self.exec(s, fr) {
                Ok(()) => {}
                Err(Sig::Err(mut e)) => {
                    let ln = stmt_line(s);
                    if e.line == 0 && ln != 0 {
                        e.line = ln; // an error raised without a position points at this statement
                    }
                    return Err(Sig::Err(e));
                }
                Err(other) => return Err(other),
            }
        }
        Ok(())
    }

    fn exec(&mut self, s: &Stmt, fr: &mut Frame) -> X<()> {
        match s {
            Stmt::Narrate(t) => {
                let text = self.render(t, fr)?;
                self.say(text)
            }
            Stmt::ExprStmt(e) => self.eval(e, fr).map(|_| ()),
            Stmt::Assign(a) => self.x_assign(a, fr),
            Stmt::If { cond, body, orelse, .. } => {
                let c = self.eval(cond, fr)?;
                if truthy(&c) { self.exec_block(body, fr) } else { self.exec_block(orelse, fr) }
            }
            Stmt::ForEach { names, iter, body, line, wher } => {
                for nm in names {
                    self.check_loop_name(nm, *line)?;
                }
                let itv = self.eval(iter, fr)?;
                for item in self.source_items(&itv, *line)? {
                    if names.len() == 1 {
                        fr.set(&names[0], item);
                    } else {
                        let parts = iterate(&item).map_err(|_| LeyError::new(format!("cannot unpack {} into {} names", fmt(&item), names.len()), *line))?;
                        if parts.len() != names.len() {
                            return err(format!("cannot unpack {} values into {} names", parts.len(), names.len()), *line);
                        }
                        for (nm, v) in names.iter().zip(parts) {
                            fr.set(nm, v);
                        }
                    }
                    if let Some(w) = wher {
                        let c = self.eval(w, fr)?;
                        if !truthy(&c) {
                            continue;
                        }
                    }
                    match self.exec_block(body, fr) {
                        Err(Sig::Skip(_)) => continue,
                        Err(Sig::Stop(_)) => break,
                        Err(e) => return Err(e),
                        Ok(()) => {}
                    }
                }
                Ok(())
            }
            Stmt::Repeat { count, body, line } => {
                let n = self.eval(count, fr)?;
                let n = match as_int(&n) { Some(n) => n, None => return err("`repeat` needs a whole number of times", *line) };
                for _ in 0..n.max(0) {
                    match self.exec_block(body, fr) {
                        Err(Sig::Skip(_)) => continue,
                        Err(Sig::Stop(_)) => break,
                        Err(e) => return Err(e),
                        Ok(()) => {}
                    }
                }
                Ok(())
            }
            Stmt::While { cond, body, line } => {
                for _ in 0..self.cfg.loop_rounds {
                    let c = self.eval(cond, fr)?;
                    if !truthy(&c) {
                        return Ok(());
                    }
                    match self.exec_block(body, fr) {
                        Err(Sig::Skip(_)) => continue,
                        Err(Sig::Stop(_)) => return Ok(()),
                        Err(e) => return Err(e),
                        Ok(()) => {}
                    }
                }
                err(
                    format!(
                        "this `while` has run {} times; does its condition ever become false? (a game that really needs more can raise `loop_rounds` under [limits] in ley.toml)",
                        self.cfg.loop_rounds
                    ),
                    *line,
                )
            }
            Stmt::Stop(l) => Err(Sig::Stop(*l)),
            Stmt::Skip(l) => Err(Sig::Skip(*l)),
            Stmt::Todo(t) => {
                let text = self.render(t, fr)?;
                self.say(format!("[TODO: {}]", text))?;
                let sc = self.cur_scene.clone().unwrap_or_else(|| "None".into());
                self.warn("N001", format!("TODO in scene `{}`: {}", sc, text));
                Ok(())
            }
            Stmt::After { count, unit, body, line } => {
                let due = self.tick_no + count * self.unit_ticks_line(unit, *line)?;
                self.sched_seq += 1;
                self.sched.push((due, self.sched_seq, Sched::Body(body.clone(), fr.clone())));
                Ok(())
            }
            Stmt::GainItem { subject, item, sign, line } => self.gain_item(subject, item, *sign, *line, fr),
            Stmt::Match { subject, arms, orelse } => {
                let v = self.eval(subject, fr)?;
                for (exprs, body) in arms {
                    for e in exprs {
                        let p = self.eval(e, fr)?;
                        if match_one(&p, &v) {
                            return self.exec_block(body, fr);
                        }
                    }
                }
                self.exec_block(orelse, fr)
            }
            Stmt::FirstTime { body, orelse, site } => {
                let key = (*site, self.cur_scene.clone().unwrap_or_default());
                if self.first_seen.insert(key) { self.exec_block(body, fr) } else { self.exec_block(orelse, fr) }
            }
            Stmt::Takes { n, unit, line } => {
                self.cost += n * self.unit_ticks_line(unit, *line)?;
                Ok(())
            }
            Stmt::Return(e) => {
                let v = match e { Some(e) => self.eval(e, fr)?, None => Value::None };
                Err(Sig::Return(v))
            }
            Stmt::Continue => Err(Sig::Continue),
            Stmt::Finish(t) => {
                let e = match t { Some(t) => self.render(t, fr)?, None => "(unnamed ending)".into() };
                self.ending = Some(e);
                self.finished = true;
                Err(Sig::Finish)
            }
            Stmt::Force { name, args, line } => {
                if !self.cfg.allow_force {
                    return err("`force next` is switched off. Add `allow_force = true` under [project] in ley.toml to use it", *line);
                }
                if !self.scenes.contains_key(name) {
                    let pool = self.scene_order.clone();
                    return err(format!("no scene called `{}`; {}", name, self.hint(name, &pool)), *line);
                }
                let mut vals = vec![];
                for (_, a) in args {
                    vals.push(self.eval(a, fr)?);
                }
                self.forced = Some((name.clone(), vals));
                Ok(())
            }
            Stmt::Fire { name, args, line, after, at } => {
                if !self.events.contains_key(name) {
                    let pool: Vec<String> = self.events.keys().cloned().collect();
                    return err(format!("no event called `{}`; {}", name, self.hint(name, &pool)), *line);
                }
                let mut vals = vec![];
                for (_, a) in args {
                    vals.push(self.eval(a, fr)?);
                }
                if after.is_none() && at.is_none() {
                    self.queue.push((name.clone(), vals));
                    return Ok(());
                }
                let due = if let Some(d) = after {
                    self.tick_no + d.count * self.unit_ticks_line(&d.unit, *line)?
                } else {
                    let (unit, expr) = at.as_ref().unwrap();
                    if *unit != self.cfg.tick_name {
                        return err(format!("`at` needs the game clock's name (`{}`), not `{}`", self.cfg.tick_name, unit), *line);
                    }
                    let v = self.eval(expr, fr)?;
                    match as_int(&v) { Some(i) => i - self.cfg.start, None => return err("`at` needs a whole number", *line) }
                };
                self.sched_seq += 1;
                self.sched.push((due, self.sched_seq, Sched::Fire(name.clone(), vals)));
                Ok(())
            }
            Stmt::CallScene { name, args, line } => {
                let sc = match self.scenes.get(name) {
                    Some(s) => s.clone(),
                    None => {
                        let pool = self.scene_order.clone();
                        return err(format!("no scene called `{}`; {}", name, self.hint(name, &pool)), *line);
                    }
                };
                let mut vals = vec![];
                for (nm, a) in args {
                    vals.push((nm.clone(), self.eval(a, fr)?));
                }
                self.depth += 1;
                if self.depth > self.cfg.call_depth {
                    self.depth = 0;
                    return err(
                        format!(
                            "scene `{}` is called from inside itself too deeply ({} levels; if a loop is meant, use `repeat` or `while`; a game that really needs more can raise `call_depth` under [limits] in ley.toml)",
                            name, self.cfg.call_depth
                        ),
                        *line,
                    );
                }
                let prev = std::mem::replace(&mut self.in_call, true);
                let r = self.run_scene(&sc, vals, *line);
                self.in_call = prev;
                self.depth = (self.depth - 1).max(0);
                r.map(|_| ())
            }
            Stmt::Hub { options, line, repeating, once_each } => {
                if !*repeating {
                    // `choice`: one pick, then the story goes on
                    return self.menu_round(options, *line, false, *once_each, fr);
                }
                for _ in 0..self.cfg.hub_rounds {
                    self.menu_round(options, *line, true, *once_each, fr)?;
                    self.settle()?;
                }
                err(
                    format!(
                        "this hub has been shown {} times in a row; is there an option that ends it with `return`? (or raise `hub_rounds` under [limits] in ley.toml)",
                        self.cfg.hub_rounds
                    ),
                    *line,
                )
            }
        }
    }

    /// Show the options once and run the one that is picked (or the `else` when nothing can be picked). Mirror of `menu_round` in interp.py.
    fn menu_round(&mut self, options: &[HubOption], line: usize, repeating: bool, once_each: bool, fr: &mut Frame) -> X<()> {
        let word = if repeating { "hub" } else { "choice" };
        type Key = (usize, Option<HKey>);
        // the options as (option, bindings, key); a `for each` option is one entry per item that passes its `where`
        let mut entries: Vec<(&HubOption, Vec<(String, Value)>, Key)> = vec![];
        for o in options {
            let ptr = o as *const HubOption as usize;
            match &o.each {
                None => entries.push((o, vec![], (ptr, None))),
                Some(e) => {
                    for nm in &e.names {
                        self.check_loop_name(nm, o.text.line)?;
                    }
                    let src = self.eval(&e.iter, fr)?;
                    for (idx, item) in self.source_items(&src, o.text.line)?.into_iter().enumerate() {
                        let mut b = vec![];
                        if e.names.len() == 1 {
                            b.push((e.names[0].clone(), item.clone()));
                        } else {
                            let parts = iterate(&item).map_err(|_| LeyError::new(format!("cannot unpack {} into {} names", fmt(&item), e.names.len()), o.text.line))?;
                            if parts.len() != e.names.len() {
                                return err(format!("cannot unpack {} values into {} names", parts.len(), e.names.len()), o.text.line);
                            }
                            for (nm, v) in e.names.iter().zip(parts) {
                                b.push((nm.clone(), v));
                            }
                        }
                        for (nm, v) in &b {
                            fr.set(nm, v.clone());
                        }
                        if let Some(w) = &e.wher {
                            if !truthy(&self.eval(w, fr)?) {
                                continue;
                            }
                        }
                        let key = hkey(&item).unwrap_or(HKey::Int(idx as i64));
                        entries.push((o, b, (ptr, Some(key))));
                    }
                }
            }
        }
        let mut avail: Vec<(&HubOption, Vec<(String, Value)>, Key, String, Option<String>)> = vec![];
        let mut locked = vec![];
        let mut fallback: Option<&HubOption> = None;
        for (o, b, key) in entries {
            for (nm, v) in &b {
                fr.set(nm, v.clone());
            }
            if o.fallback {
                fallback = Some(o);
                continue;
            }
            let ok = match &o.guard {
                None => true,
                Some(g) => truthy(&self.eval(g, fr)?),
            };
            if !ok {
                continue;
            }
            if (o.once || once_each) && self.used_options.contains(&key) {
                if o.greyed {
                    locked.push((self.render(&o.text, fr)?, "used".to_string()));
                }
                continue;
            }
            let open = match &o.needs {
                None => true,
                Some(n) => truthy(&self.eval(n, fr)?),
            };
            if open {
                let text = self.render(&o.text, fr)?;
                let hint = match &o.hint { Some(h) => Some(self.render(h, fr)?), None => None };
                avail.push((o, b, key, text, hint));
            } else {
                locked.push((self.render(&o.text, fr)?, lock_reason(o.needs.as_ref().unwrap())));
            }
        }
        self.locked = locked;
        if let Some(log) = self.hub_log.as_mut() {
            for o in options {
                if !o.fallback {
                    log.declared.insert((o.text.line, option_label(&o.text)));
                }
            }
            for a in &avail {
                log.offered.insert((a.0.text.line, option_label(&a.0.text)));
            }
        }
        if avail.is_empty() {
            if let Some(f) = fallback {
                return self.exec_block(&f.body, fr);
            }
            return err(
                format!("every option of this {} is switched off, locked or used up, so the player is stuck (an `else` option at the end can say what happens then)", word),
                line,
            );
        }
        let texts: Vec<String> = avail.iter().map(|a| a.3.clone()).collect();
        self.hints = avail.iter().map(|a| a.4.clone()).collect();
        let k = self.choose_option(&texts)?;
        let (o, b, key, _, _) = &avail[k];
        for (nm, v) in b {
            fr.set(nm, v.clone());
        }
        if let Some(log) = self.hub_log.as_mut() {
            log.chosen.insert((o.text.line, option_label(&o.text)));
        }
        if o.once || once_each {
            self.used_options.insert(key.clone());
        }
        self.picked_label = o.label.clone().unwrap_or_default();
        self.picked_n = k as i64 + 1;
        self.exec_block(&o.body, fr)
    }

    fn gain_item(&mut self, subject: &Expr, item: &Expr, sign: i64, line: usize, fr: &mut Frame) -> X<()> {
        let subj = self.eval(subject, fr)?;
        if let Expr::Name(id, _) = item {
            if self.traits.contains_key(id) {
                let ob = match &subj {
                    Value::Obj(o) => o.clone(),
                    _ => return err(format!("only a person or thing can gain the trait `{}`", id), line),
                };
                if sign > 0 {
                    self.gain_trait(&ob, id)?;
                } else {
                    let mut ex = ob.extra.borrow_mut();
                    if let Some(p) = ex.iter().position(|x| x == id) {
                        ex.remove(p);
                    } else {
                        return err(format!("`{}` cannot lose `{}`: it was not gained while playing", ob.show(), id), line);
                    }
                }
                return Ok(());
            }
        }
        let v = self.eval(item, fr)?;
        match &subj {
            Value::List(l) => {
                if sign > 0 {
                    l.borrow_mut().push(v);
                } else {
                    let pos = l.borrow().iter().position(|x| py_eq(x, &v));
                    match pos {
                        Some(p) => { l.borrow_mut().remove(p); }
                        None => return err(format!("{} is not in the list, so it cannot be lost", fmt(&v)), line),
                    }
                }
            }
            Value::Set(s) => {
                if sign > 0 {
                    if s.borrow_mut().insert(v.clone(), Value::None).is_none() {
                        return err(format!("cannot put {} in a set", fmt(&v)), line);
                    }
                } else {
                    s.borrow_mut().remove(&v);
                }
            }
            Value::Counter(c) => {
                let cur = match c.borrow().get(&v) { Some(Value::Int(i)) => *i, _ => 0 };
                c.borrow_mut().insert(v, Value::Int((cur + sign).max(0)));
            }
            _ => return err("`gains` and `loses` work on a number, a list, a set, a counter, or a trait on a person", line),
        }
        Ok(())
    }

    pub fn gain_trait(&mut self, obj: &Rc<Obj>, tname: &str) -> X<()> {
        let declared = self.types[&*obj.typ].decl.as_ref().map(|d| d.traits.contains(&tname.to_string())).unwrap_or(false);
        if obj.extra.borrow().iter().any(|x| x == tname) || declared {
            return Ok(());
        }
        let t = self.traits[tname].clone();
        for f in &t.fields {
            if !obj.has(&f.name) {
                let v = match &f.value { Some(e) => self.eval(e, &Frame::with_self(obj.clone()))?, None => Value::None };
                obj.set(&f.name, v);
            }
        }
        obj.extra.borrow_mut().push(tname.to_string());
        Ok(())
    }

    pub fn triggers_of(&self, obj: &Rc<Obj>) -> Vec<Rc<Trigger>> {
        let mut v = self.types[&*obj.typ].triggers.clone();
        for tn in obj.extra.borrow().iter() {
            v.extend(self.traits[tn].triggers.iter().cloned());
        }
        v
    }

    fn target_key(&mut self, t: &Expr, fr: &Frame, line: usize) -> X<(usize, String)> {
        self.raw += 1;
        let r = (|| -> X<(usize, String)> {
            match t {
                Expr::Name(id, _) => {
                    if fr.has(id) {
                        return err("a temporary change needs a variable or a field, not a local name", line);
                    }
                    if let Some(o) = &fr.self_obj {
                        if o.has(id) {
                            return Ok((o.id(), id.clone()));
                        }
                    }
                    if self.globals.contains_key(id) {
                        return Ok((0, id.clone()));
                    }
                    let pool: Vec<String> = self.globals.keys().cloned().collect();
                    err(format!("I don't know the name `{}`; {}", id, self.hint(id, &pool)), line)
                }
                Expr::Attr(oe, name, _) => match self.eval(oe, fr)? {
                    Value::Obj(o) if o.has(name) => Ok((o.id(), name.clone())),
                    _ => err(format!("cannot change `.{}` here", name), line),
                },
                _ => err("a temporary change needs a variable or a field", line),
            }
        })();
        self.raw -= 1;
        r
    }

    fn range_of(&mut self, t: &Expr, fr: &Frame) -> X<Option<(f64, f64)>> {
        let conv = |r: Option<&(Num, Num)>| r.map(|(lo, hi)| (num_to_f(lo), num_to_f(hi)));
        Ok(match t {
            Expr::Name(id, _) => {
                if fr.has(id) {
                    None
                } else if let Some(o) = fr.self_obj.as_ref().filter(|o| o.has(id)) {
                    conv(self.types[&*o.typ].ranges.get(id))
                } else {
                    conv(self.granges.get(id))
                }
            }
            Expr::Attr(oe, name, _) => match self.eval(oe, fr)? {
                Value::Obj(o) => conv(self.types[&*o.typ].ranges.get(name)),
                _ => None,
            },
            Expr::Index(oe, _, _) => match self.eval(oe, fr)? {
                Value::Relation(r) => conv(self.rel_ranges.get(&*r.name)),
                _ => None,
            },
            _ => None,
        })
    }

    /// Where a fairmath percentage moves the value to: the declared top for `+=`, the declared bottom for `-=`, or what `toward` says.
    fn fair_target(&mut self, s: &Rc<AssignNode>, t: &Expr, fr: &mut Frame) -> X<f64> {
        if let Some(Toward::To(e)) = &s.toward {
            let v = self.eval(e, fr)?;
            return match as_num(&v) {
                Some(x) => Ok(x),
                None => err(format!("`toward` needs a number, not {}", fmt(&v)), s.line),
            };
        }
        let rng = self.range_of(t, fr)?;
        let (lo, hi) = match rng {
            Some(r) => r,
            None => {
                let what = match t {
                    Expr::Name(id, _) => id.clone(),
                    Expr::Attr(_, n, _) => n.clone(),
                    _ => "this value".to_string(),
                };
                return err(
                    format!(
                        "a percentage change like `{} 10%` moves `{}` toward the top or bottom of its range, but `{}` has no range. Declare one, for example `{}: int[0..100] = 50`, or say where it goes: `gains 10% toward 100`",
                        s.op, what, what, what
                    ),
                    s.line,
                );
            }
        };
        Ok(match &s.toward {
            Some(Toward::Min) => lo,
            Some(Toward::Max) => hi,
            _ => if s.op == "+=" { hi } else { lo },
        })
    }

    /// What the player sees for `stats`: the game's own `fn stats_screen(who)` when it has one, else the plain sheet.
    /// Showing it must never change the game, so the random streams and text variants are put back afterwards.
    pub fn stats_text(&mut self, o: &Rc<Obj>) -> X<String> {
        if let Some(f) = self.fns.get("stats_screen").cloned() {
            if f.params.len() == 1 && !self.in_stats {
                let (rngs, sites) = (self.rngs.clone(), self.sites.clone());
                self.in_stats = true;
                let r = self.call_fn(&f, vec![Value::Obj(o.clone())], vec![], Frame::new(), f.line);
                self.in_stats = false;
                self.rngs = rngs;
                self.sites = sites;
                return match r? {
                    Value::Str(s) => Ok(s.to_string()),
                    _ => err("`stats_screen` must return the text to show (use `return \"...\"`)", f.line),
                };
            }
        }
        Ok(self.sheet_text(o))
    }

    fn x_assign(&mut self, s: &Rc<AssignNode>, fr: &mut Frame) -> X<()> {
        if s.is_let {
            let name = match &s.targets[0] {
                Expr::Name(n, _) => n.clone(),
                _ => String::new(),
            };
            let me = Rc::as_ptr(s) as usize;
            if fr.has(&name) && !fr.lets.iter().any(|(n, id)| *n == name && *id == me) {
                return err(format!("`{}` already exists here. To change it, write `{} = ...` without `let`", name, name), s.line);
            }
            if self.check_loop_name(&name, s.line).is_err() || fr.self_obj.as_ref().map(|o| o.has(&name)).unwrap_or(false) {
                return err(format!("`{}` is already used for something else, so a `let` cannot use it as its own name. Pick another name", name), s.line);
            }
            let v = self.eval(&s.value, fr)?;
            fr.set(&name, v);
            if !fr.lets.iter().any(|(n, id)| *n == name && *id == me) {
                fr.lets.retain(|(n, _)| *n != name);
                fr.lets.push((name, me));
            }
            return Ok(());
        }
        if s.gain {
            self.raw += 1;
            let cur = self.eval(&s.targets[0], fr);
            self.raw -= 1;
            let cur = cur?;
            if matches!(cur, Value::List(_) | Value::Set(_) | Value::Counter(_)) {
                return self.gain_item(&s.targets[0], &s.value, if s.op == "+=" { 1 } else { -1 }, s.line, fr);
            }
        }
        if s.lasting.is_some() || s.until.is_some() {
            let key = self.target_key(&s.targets[0], fr, s.line)?;
            let val = self.eval(&s.value, fr)?;
            let exp = match &s.lasting {
                Some(d) => Some(self.tick_no + d.count * self.unit_ticks_line(&d.unit, s.line)?),
                None => None,
            };
            let until = s.until.as_ref().map(|e| (e.clone(), fr.clone()));
            let pct = matches!(val, Value::Pct(_));
            self.temp.push(Temp { key, op: s.op.clone(), val, pct, exp, until, done: false });
            return Ok(());
        }
        if s.targets.len() > 1 {
            let vals = self.eval(&s.value, fr)?;
            let parts = iterate(&vals).map_err(|_| LeyError::new(format!("cannot unpack {} into {} names", fmt(&vals), s.targets.len()), s.line))?;
            if parts.len() != s.targets.len() {
                return err(format!("cannot unpack {} values into {} names", parts.len(), s.targets.len()), s.line);
            }
            for (t, v) in s.targets.iter().zip(parts) {
                self.store(t, v, fr, s.line)?;
            }
            return Ok(());
        }
        let t = &s.targets[0];
        let mut v = self.eval(&s.value, fr)?;
        if s.op != "=" {
            self.raw += 1;
            let cur = self.eval(t, fr);
            self.raw -= 1;
            let cur = cur?;
            let opc = s.op.chars().next().unwrap();
            let nv = if let (Value::Pct(p), "+=" | "-=") = (&v, s.op.as_str()) {
                match as_num(&cur) {
                    Some(c) if s.toward.is_some() || self.cfg.percent_mode == "fairmath" => {
                        let t = self.fair_target(s, t, fr)?;
                        Value::Float(c + (t - c) * p)
                    }
                    Some(c) => Value::Float(c * (if s.op == "+=" { 1.0 + p } else { 1.0 - p })),
                    None => return err(format!("cannot use `{}` on {} and {}", opc, fmt(&cur), fmt(&v)), s.line),
                }
            } else {
                binop(opc, &cur, &v, s.line)?
            };
            v = match (&cur, &nv) {
                (Value::Int(_), Value::Float(f) | Value::Pct(f)) => Value::Int(round_half_away(*f)),
                _ => nv,
            };
        }
        self.store(t, v, fr, s.line)
    }

    fn store(&mut self, t: &Expr, v: Value, fr: &mut Frame, line: usize) -> X<()> {
        match t {
            Expr::Name(id, _) => self.assign_name(id, v, fr, line),
            Expr::Attr(oe, name, _) => match self.eval(oe, fr)? {
                Value::Obj(o) => self.set_field(&o, name, v, line),
                _ => err(format!("cannot set `.{}` here", name), line),
            },
            Expr::Index(oe, args, _) => {
                let o = self.eval(oe, fr)?;
                let mut a = vec![];
                for x in args {
                    a.push(self.eval(x, fr)?);
                }
                if let Value::Relation(r) = &o {
                    if let (Some((lo, hi)), Some(x)) = (self.rel_ranges.get(&*r.name).cloned(), as_num(&v)) {
                        let (l, h) = (num_to_f(&lo), num_to_f(&hi));
                        if !matches!(v, Value::Bool(_)) && !(l <= x && x <= h) {
                            self.warn("T010", format!("relation {} went out of its range {}..{} (value {})", r.name, num_str(&lo), num_str(&hi), fmt(&v)));
                        }
                    }
                    if a.len() != 2 {
                        return err("a relation is set with two things, like `trust[a, b] = 5`", line);
                    }
                    let key = r.key(&a[0], &a[1]);
                    r.data.borrow_mut().insert(key, v);
                    return Ok(());
                }
                let k = if a.len() == 1 { a.pop().unwrap() } else { tuple_v(a) };
                set_index(&o, k, v, line)
            }
            _ => err("cannot assign to this", line),
        }
    }

    pub fn choose_option(&mut self, texts: &[String]) -> X<usize> {
        let n = texts.len();
        let mut ch = std::mem::replace(&mut self.chooser, Chooser::Random);
        let k = match &mut ch {
            Chooser::Scripted(list, idx) if *idx < list.len() => {
                let k = list[*idx];
                *idx += 1;
                k.saturating_sub(1).min(n - 1)
            }
            Chooser::Search { prefix, sizes, taken } => {
                let i = sizes.len();
                sizes.push(n);
                let c = if i < prefix.len() { prefix[i].min(n - 1) } else { self.rngs.get_mut("player").unwrap().below(n as u64) as usize };
                taken.push(c);
                c
            }
            Chooser::Interactive { project, seed, replay, picks, migrate, idx, recap } => {
                let mut k: Option<usize> = None;
                if *idx < replay.len() {
                    let mut kk = replay[*idx];
                    if *migrate && *idx < picks.len() {
                        let mut want = picks[*idx].clone();
                        if let Some((_, to)) = self.cfg.renamed.iter().find(|(from, _)| *from == want) {
                            want = to.clone();
                        }
                        match texts.iter().position(|t| *t == want) {
                            Some(p) => kk = p + 1,
                            None => {
                                println!("[the game has changed: the option \"{}\" is gone, so the replay stops here and you play on from this point]", want);
                                let total = *idx;
                                replay.clear();
                                picks.clear();
                                *migrate = false;
                                *recap = false;
                                self.print_recap(total);
                                kk = 0;
                            }
                        }
                    }
                    if kk != 0 {
                        *idx += 1;
                        *recap = *idx == replay.len();
                        k = Some(kk.saturating_sub(1).min(n - 1));
                    }
                }
                match k {
                    Some(k) => k,
                    None => {
                        if *recap {
                            *recap = false;
                            self.print_recap(replay.len());
                        }
                        let (project, seed) = (project.clone(), *seed);
                        match self.ask(texts, &project, seed) {
                            Ok(k) => k,
                            Err(sig) => {
                                self.chooser = ch;
                                return Err(sig);
                            }
                        }
                    }
                }
            }
            _ => self.rngs.get_mut("player").unwrap().below(n as u64) as usize,
        };
        self.chooser = ch;
        self.pick_log.push(texts[k].clone());
        self.answer_marks.push(self.answers_log.len());
        self.choice_log.push(k + 1);
        self.say(format!("  > {}", texts[k]))?;
        Ok(k)
    }

    /// Ask the player to type something. A saved or scripted answer is used first; a person at the keyboard is asked;
    /// otherwise the seeded player picks one of `samples`. Mirror of `ask_text` in interp.py.
    pub fn ask_text(&mut self, prompt: &str, samples: &[String], blank: bool) -> X<String> {
        self.say(prompt.to_string())?;
        let text = if !self.answer_queue.is_empty() {
            self.answer_queue.remove(0)
        } else if self.live_ask {
            use std::io::{BufRead, Write};
            loop {
                print!("> ");
                let _ = std::io::stdout().flush();
                let mut line = String::new();
                if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
                    std::process::exit(0);
                }
                let line = clean_answer(&line, self.cfg.answer_chars.max(1) as usize);
                if line == "quit" {
                    std::process::exit(0);
                }
                if !line.is_empty() || blank {
                    break line;
                }
                println!("  Please type something.");
            }
        } else {
            let k = self.rngs.get_mut("player").unwrap().below(samples.len() as u64) as usize;
            samples[k].clone()
        };
        let mut text = clean_answer(&text, self.cfg.answer_chars.max(1) as usize);
        if text.is_empty() && !blank && !samples.is_empty() {
            text = samples[0].clone();
        }
        self.answers_log.push(text.clone());
        self.say(format!("  > {}", text))?;
        Ok(text)
    }

    fn print_recap(&mut self, n_choices: usize) {
        self.echo = true;
        let start = self.out.iter().rposition(|l| l.starts_with("--- ")).unwrap_or(0);
        println!("[resumed at {} {}, after {} choices]", self.cfg.tick_name, self.tick_no, n_choices);
        for l in &self.out[start..] {
            println!("{}", l);
        }
    }

    /// The prompt: type a number to choose, `save FILE` to save at this exact moment, `quit` to stop.
    fn ask(&mut self, texts: &[String], project: &str, seed: i64) -> X<usize> {
        use std::io::{BufRead, Write};
        for (i, t) in texts.iter().enumerate() {
            println!("  {}. {}", i + 1, t);
            if let Some(Some(h)) = self.hints.get(i) {
                println!("       {}", h);
            }
        }
        for (t, why) in &self.locked {
            println!("  (locked) {}  [{}]", t, why);
        }
        loop {
            print!("> ");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
                std::process::exit(0);
            }
            let line = line.trim();
            if line == "saves" {
                let slots = crate::save::list_slots(project);
                println!("  saves: {}", if slots.is_empty() { "(none yet; type `save NAME`)".to_string() } else { slots.join(", ") });
                continue;
            }
            if line.starts_with("save") {
                let t = line[4..].trim();
                let name = if t.is_empty() { "game" } else { t };
                let target = match crate::save::slot_path(project, name) {
                    Ok(p) => p,
                    Err(e) => { println!("  ({})", e); continue; }
                };
                if let Some(dir) = std::path::Path::new(&target).parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                match crate::save::write_save(&target, project, seed, &self.choice_log, &self.answers_log, &self.pick_log, &self.checkpoints, self.tick_no, self.scene_count, &self.ending) {
                    Ok(()) => println!("  (saved to {}; load it with `load {}` or --load {})", target, name, target),
                    Err(e) => println!("  ({})", e),
                }
                continue;
            }
            if let Some(name) = line.strip_prefix("load ") {
                let name = name.trim();
                let target = match crate::save::slot_path(project, name) {
                    Ok(p) => p,
                    Err(e) => { println!("  ({})", e); continue; }
                };
                if !std::path::Path::new(&target).exists() {
                    println!("  (there is no save called {}; `saves` lists them)", name);
                    continue;
                }
                match crate::save::read_save(&target) {
                    Ok(d) => {
                        self.reload = Some(Reload { choices: d.choices, picks: d.picks, answers: d.answers, migrate: d.program != crate::save::program_fingerprint(project) });
                        return Err(Sig::Reload);
                    }
                    Err(e) => { println!("  ({})", e); continue; }
                }
            }
            if line == "checkpoints" {
                let names: Vec<String> = self.checkpoints.iter().map(|c| c.0.clone()).collect();
                println!("  checkpoints: {}", if names.is_empty() { "(none yet)".to_string() } else { names.join(", ") });
                continue;
            }
            if line == "back" || line.starts_with("back ") {
                if !self.cfg.allow_back {
                    println!("  (this game does not allow going back)");
                    continue;
                }
                let want = line[4..].trim();
                let (keep, keep_a) = if !want.is_empty() {
                    match self.checkpoints.iter().rev().find(|c| c.0 == want) {
                        Some(c) => (c.1, c.2),
                        None => { println!("  (there is no checkpoint called {}; `checkpoints` lists them)", want); continue; }
                    }
                } else {
                    if self.choice_log.is_empty() {
                        println!("  (nothing to go back to yet)");
                        continue;
                    }
                    let keep = self.choice_log.len() - 1;
                    (keep, self.answer_marks[keep])
                };
                self.reload = Some(Reload { choices: self.choice_log[..keep].to_vec(), picks: self.pick_log[..keep].to_vec(), answers: self.answers_log[..keep_a].to_vec(), migrate: false });
                return Err(Sig::Reload);
            }
            if line == "quit" {
                std::process::exit(0);
            }
            if line == "stats" || line == "sheet" || line == "inventory" {
                match self.instances.get("player") {
                    Some(Value::Obj(p)) => {
                        let p = p.clone();
                        match self.stats_text(&p) {
                            Ok(t) => println!("{}", t),
                            Err(Sig::Err(e)) => println!("  error: {}", e),
                            Err(_) => {}
                        }
                    }
                    _ => println!("  (this game has no player character)"),
                }
                continue;
            }
            if let Ok(k) = line.parse::<usize>() {
                if k >= 1 && k <= texts.len() {
                    return Ok(k - 1);
                }
            }
            println!("  Please type one of the numbers (or `stats`, `back`, `save NAME`, `load NAME`, or `quit`).");
        }
    }

    // ------------------------------------------------------- scenes
    pub fn run_scene(&mut self, scene: &Rc<SceneDecl>, args: Vec<(Option<String>, Value)>, line: usize) -> X<bool> {
        let names = &scene.params;
        let mut fr = Frame::new();
        let pos: Vec<&Value> = args.iter().filter(|(n, _)| n.is_none()).map(|(_, v)| v).collect();
        for (nm, v) in names.iter().zip(pos) {
            fr.set(nm, v.clone());
        }
        for (nm, v) in args.iter().filter_map(|(n, v)| n.as_ref().map(|n| (n, v))) {
            if !names.contains(nm) {
                return err(format!("scene `{}` has no parameter `{}`; {}", scene.name, nm, self.hint(nm, names)), line);
            }
            fr.set(nm, v.clone());
        }
        for nm in names {
            if !fr.has(nm) {
                match scene.defaults.iter().find(|(n, _)| n == nm) {
                    Some((_, e)) => {
                        let v = self.eval(e, &mut fr)?;
                        fr.set(nm, v);
                    }
                    None => return err(format!("scene `{}` needs a value for `{}`", scene.name, nm), line),
                }
            }
        }
        match &scene.takes {
            None => {
                if !self.in_call {
                    self.cost += 1;
                }
            }
            Some((n, u)) => self.cost += n * self.unit_ticks_line(u, scene.line)?,
        }
        self.played.insert(scene.name.clone());
        *self.visits.entry(scene.name.clone()).or_insert(0) += 1;
        *self.times.entry(('s', scene.name.clone())).or_insert(0) += 1;
        self.last.insert(('s', scene.name.clone()), self.tick_no);
        let prev = self.cur_scene.replace(scene.name.clone());
        let r = self.exec_block(&scene.body, &mut fr);
        self.cur_scene = prev;
        match r {
            Ok(()) => Ok(false),
            Err(Sig::Return(_)) => Ok(true),
            Err(e) => Err(e),
        }
    }

    // ------------------------------------------------------ the loop
    fn entries(&self) -> Vec<(i64, usize, Rc<Trigger>, Option<Rc<Obj>>, String)> {
        let mut entries: Vec<(i64, usize, Rc<Trigger>, Option<Rc<Obj>>, String)> =
            self.rules.iter().enumerate().map(|(i, r)| (r.prio, i, r.tr.clone(), None, r.name.clone())).collect();
        let mut seq = entries.len();
        for obj in &self.inst_order {
            for tr in self.triggers_of(obj) {
                entries.push((0, seq, tr, Some(obj.clone()), obj.typ.to_string()));
                seq += 1;
            }
        }
        entries.sort_by_key(|e| (-e.0, e.1));
        entries
    }

    fn run_tick_rules(&mut self) -> X<()> {
        for (_, _, tr, obj, _) in self.entries() {
            if tr.kind != TrigKind::Every {
                continue;
            }
            let period = tr.count * self.unit_ticks_line(&tr.unit, tr.line)?;
            if period <= 0 {
                return err("`every` needs a time of at least 1", tr.line);
            }
            if self.tick_no % period != 0 {
                continue;
            }
            if !self.may_run(&tr, &obj)? {
                continue;
            }
            self.run_trigger(&tr, &obj, vec![])?;
            self.process_events()?;
        }
        Ok(())
    }

    fn run_due(&mut self) -> X<()> {
        let mut due: Vec<(i64, i64, Sched)> = vec![];
        let mut rest = vec![];
        for it in std::mem::take(&mut self.sched) {
            if it.0 <= self.tick_no { due.push(it) } else { rest.push(it) }
        }
        self.sched = rest;
        due.sort_by_key(|i| (i.0, i.1));
        for (_, _, kind) in due {
            match kind {
                Sched::Fire(name, args) => self.queue.push((name, args)),
                Sched::Body(body, mut fr) => {
                    self.say(format!("--- after ({} {}) ---", self.cfg.tick_name, self.tick_no + self.cfg.start))?;
                    self.exec_block(&body, &mut fr)?;
                }
            }
            self.process_events()?;
        }
        Ok(())
    }

    pub fn site_rng(&mut self, site: &str) -> &mut LeyRandom {
        let seed = self.cfg.seed;
        self.site_rngs.entry(site.to_string()).or_insert_with(|| LeyRandom::new(&format!("{}:chance:{}", seed, site)))
    }

    fn may_run(&mut self, tr: &Rc<Trigger>, obj: &Option<Rc<Obj>>) -> X<bool> {
        let key = (Rc::as_ptr(tr) as usize, obj.as_ref().map(|o| o.id()).unwrap_or(0));
        if let Some(cd) = &tr.cooldown {
            let ticks = cd.count * self.unit_ticks_line(&cd.unit, tr.line)?;
            if let Some(last) = self.cd.get(&key) {
                if self.tick_no - last < ticks {
                    return Ok(false);
                }
            }
        }
        if let Some(ch) = tr.chance {
            let ident = obj.as_ref().and_then(|o| o.ident.clone()).map(|s| s.to_string()).unwrap_or_default();
            let site = site_repr(&[SiteBit::S("rule"), SiteBit::S(&tr.rule), SiteBit::I(tr.line as i64), SiteBit::S(&ident)]);
            if self.site_rng(&site).random() >= ch {
                return Ok(false);
            }
        }
        self.cd.insert(key, self.tick_no);
        if !tr.rule.is_empty() {
            *self.times.entry(('r', tr.rule.clone())).or_insert(0) += 1;
            self.last.insert(('r', tr.rule.clone()), self.tick_no);
        }
        Ok(true)
    }

    fn scene_cooling(&self, sc: &SceneDecl) -> X<bool> {
        match &sc.cooldown {
            None => Ok(false),
            Some(c) => match self.last.get(&('s', sc.name.clone())) {
                None => Ok(false),
                Some(l) => Ok(self.tick_no - l < c.count * self.unit_ticks_line(&c.unit, sc.line)?),
            },
        }
    }

    fn run_trigger(&mut self, tr: &Rc<Trigger>, obj: &Option<Rc<Obj>>, bound: Vec<(Rc<str>, Value)>) -> X<()> {
        let mut fr = Frame { locals: bound, self_obj: obj.clone(), lets: vec![] };
        if let Some(var) = &tr.each_var {
            let v = self.eval(tr.each_expr.as_ref().unwrap(), &fr)?;
            let items = iterate(&v).map_err(|_| LeyError::new(format!("cannot loop over {}", fmt(&v)), tr.line))?;
            for item in items {
                fr.set(var, item);
                self.exec_block(&tr.body, &mut fr)?;
            }
        } else {
            self.exec_block(&tr.body, &mut fr)?;
        }
        Ok(())
    }

    pub fn process_events(&mut self) -> X<()> {
        let mut n = 0;
        while !self.queue.is_empty() {
            n += 1;
            if n > 1000 {
                self.queue.clear();
                return err("events keep firing each other (more than 1000); is there a loop?", 0);
            }
            let (name, args) = self.queue.remove(0);
            let entries = self.entries();
            *self.times.entry(('e', name.clone())).or_insert(0) += 1;
            self.last.insert(('e', name.clone()), self.tick_no);
            for (_, _, tr, obj, _) in entries {
                if tr.kind == TrigKind::On && tr.event == name {
                    if !self.may_run(&tr, &obj)? {
                        continue;
                    }
                    let bound: Vec<(Rc<str>, Value)> = tr.event_params.iter().zip(args.iter()).map(|(p, a)| (p.as_str().into(), a.clone())).collect();
                    self.run_trigger(&tr, &obj, bound)?;
                }
            }
            for sn in self.scene_order.clone() {
                let sc = self.scenes[&sn].clone();
                if sc.on_event.as_deref() == Some(&name) {
                    self.pending.push((sc.priority, self.pending.len(), sc, args.clone()));
                }
            }
        }
        Ok(())
    }

    fn candidates(&mut self) -> X<Vec<Rc<SceneDecl>>> {
        let mut eligible: Vec<Rc<SceneDecl>> = vec![];
        let fr = Frame::new();
        for name in self.scene_order.clone() {
            let sc = self.scenes[&name].clone();
            if let Some(q) = &sc.sequence {
                if self.played.contains(&name) {
                    continue;
                }
                let order = &self.seq[q];
                let idx = order.iter().position(|x| *x == name).unwrap();
                if order[..idx].iter().any(|x| !self.played.contains(x)) {
                    continue;
                }
                let ok = match &sc.when { None => true, Some(w) => truthy(&self.eval(w, &fr)?) };
                if ok {
                    eligible.push(sc);
                }
                continue;
            }
            let w = match &sc.when {
                None => continue,
                Some(w) => w,
            };
            if sc.once && self.played.contains(&name) {
                continue;
            }
            if !sc.params.is_empty() {
                continue;
            }
            if truthy(&self.eval(w, &fr)?) && !self.scene_cooling(&sc)? {
                eligible.push(sc);
            }
        }
        let mut prios: Vec<i64> = eligible.iter().map(|s| s.priority).collect();
        prios.sort();
        prios.dedup();
        for pr in prios.into_iter().rev() {
            let group: Vec<Rc<SceneDecl>> = eligible.iter().filter(|s| s.priority == pr).cloned().collect();
            let mut passed = vec![];
            for sc in group {
                let ok = match sc.chance {
                    None => true,
                    Some(c) => {
                        let site = site_repr(&[SiteBit::S("scene"), SiteBit::S(&sc.name)]);
                        self.site_rng(&site).random() < c
                    }
                };
                if ok {
                    passed.push(sc);
                }
            }
            if !passed.is_empty() {
                passed.sort_by(|a, b| a.name.cmp(&b.name));
                return Ok(passed);
            }
        }
        Ok(vec![])
    }

    fn choose_scene(&mut self) -> X<Option<(Rc<SceneDecl>, Vec<Value>)>> {
        if let Some((name, args)) = self.forced.take() {
            return Ok(Some((self.scenes[&name].clone(), args)));
        }
        let c = self.candidates()?;
        if c.is_empty() {
            return Ok(None);
        }
        let i = if c.len() == 1 { 0 } else { self.rngs.get_mut("director").unwrap().below(c.len() as u64) as usize };
        Ok(Some((c[i].clone(), vec![])))
    }

    fn play(&mut self, sc: &Rc<SceneDecl>, args: Vec<Value>, triggered: bool) -> X<()> {
        self.scene_count += 1;
        self.say(format!(
            "--- {} ({} {}){} ---",
            sc.name,
            self.cfg.tick_name,
            self.tick_no + self.cfg.start,
            if triggered { " [triggered]" } else { "" }
        ))?;
        let prev = std::mem::replace(&mut self.in_call, triggered);
        let r = self.run_scene(sc, args.into_iter().map(|a| (None, a)).collect(), sc.line);
        self.in_call = prev;
        match r {
            Ok(returned) => {
                if !returned && sc.sequence.is_none() && !triggered {
                    self.warn("F007", format!("scene `{}` ran to its end with no hub, `continue`, `return` or `finish_game`; treated as `continue`", sc.name));
                }
            }
            Err(Sig::Continue) | Err(Sig::Finish) => {}
            Err(Sig::Stop(l)) | Err(Sig::Skip(l)) => return err("`stop` and `skip` only work inside a loop (`for each`, `repeat`, `while`)", l),
            Err(e) => return Err(e),
        }
        self.process_events()?;
        self.settle()
    }

    fn step(&mut self) -> X<bool> {
        match self.choose_scene()? {
            None => {
                self.stop = Some("stuck".into());
                Ok(false)
            }
            Some((sc, args)) => {
                self.play(&sc, args, false)?;
                Ok(true)
            }
        }
    }

    fn drain(&mut self, max_scenes: i64) -> X<()> {
        while !self.pending.is_empty() && !self.finished && self.scene_count < max_scenes {
            self.pending.sort_by_key(|x| (-x.0, x.1));
            let (_, _, sc, args) = self.pending.remove(0);
            if (sc.once && self.played.contains(&sc.name)) || self.scene_cooling(&sc)? {
                continue;
            }
            self.play(&sc, args, true)?;
        }
        Ok(())
    }

    fn watchers(&self) -> Vec<(i64, usize, WRef, Option<Rc<Obj>>)> {
        let mut out = vec![];
        let mut seq = 0;
        for r in &self.rules {
            if r.tr.kind == TrigKind::Whenever {
                out.push((r.prio, seq, WRef::Trig(r.tr.clone()), None));
                seq += 1;
            }
        }
        for obj in &self.inst_order {
            for tr in self.triggers_of(obj) {
                if tr.kind == TrigKind::Whenever {
                    out.push((0, seq, WRef::Trig(tr), Some(obj.clone())));
                    seq += 1;
                }
            }
        }
        for name in &self.scene_order {
            let sc = &self.scenes[name];
            if sc.whenever.is_some() {
                out.push((sc.priority, seq, WRef::Scene(sc.clone()), None));
                seq += 1;
            }
        }
        out
    }

    fn check_watchers(&mut self, record_only: bool) -> X<Vec<(i64, usize, WRef, Option<Rc<Obj>>, Vec<(Rc<str>, Value)>)>> {
        let mut fired = vec![];
        for (prio, seq, wref, obj) in self.watchers() {
            let (refid, combos): (usize, Vec<(Vec<(Rc<str>, Value)>, Option<Value>, Expr)>) = match &wref {
                WRef::Scene(sc) => (Rc::as_ptr(sc) as usize, vec![(vec![], None, sc.whenever.clone().unwrap())]),
                WRef::Trig(tr) => {
                    let id = Rc::as_ptr(tr) as usize;
                    if let Some(var) = &tr.each_var {
                        let fr = Frame { locals: vec![], self_obj: obj.clone(), lets: vec![] };
                        let v = self.eval(tr.each_expr.as_ref().unwrap(), &fr)?;
                        let items = iterate(&v).map_err(|_| LeyError::new(format!("cannot loop over {}", fmt(&v)), tr.line))?;
                        (id, items.into_iter().map(|it| (vec![(var.as_str().into(), it.clone())], Some(it), tr.cond.clone().unwrap())).collect())
                    } else {
                        (id, vec![(vec![], None, tr.cond.clone().unwrap())])
                    }
                }
            };
            for (loc, item, cond) in combos {
                let fr = Frame { locals: loc.clone(), self_obj: obj.clone(), lets: vec![] };
                let truth = truthy(&self.eval(&cond, &fr)?);
                let item_id = match &item {
                    None | Some(Value::None) => 0,
                    Some(Value::Obj(o)) => o.id(),
                    Some(v) => {
                        use std::hash::{Hash, Hasher};
                        let mut h = std::collections::hash_map::DefaultHasher::new();
                        hkey(v).hash(&mut h);
                        (h.finish() as usize) | 1
                    }
                };
                let key = (refid, obj.as_ref().map(|o| o.id()).unwrap_or(0), item_id);
                let was = *self.prev.get(&key).unwrap_or(&false);
                self.prev.insert(key, truth);
                if truth && !was && !record_only {
                    let w2 = match &wref { WRef::Scene(s) => WRef::Scene(s.clone()), WRef::Trig(t) => WRef::Trig(t.clone()) };
                    fired.push((-prio, seq, w2, obj.clone(), loc));
                }
            }
        }
        fired.sort_by_key(|f| (f.0, f.1));
        Ok(fired)
    }

    fn expire_untils(&mut self) -> X<()> {
        if self.temp.is_empty() {
            return Ok(());
        }
        self.raw += 1;
        let mut r = Ok(());
        for i in 0..self.temp.len() {
            if self.temp[i].done {
                continue;
            }
            if let Some((e, f)) = self.temp[i].until.clone() {
                match self.eval(&e, &f) {
                    Ok(v) => {
                        if truthy(&v) {
                            self.temp[i].done = true;
                        }
                    }
                    Err(x) => {
                        r = Err(x);
                        break;
                    }
                }
            }
        }
        self.raw -= 1;
        self.eff_dirty = true;
        r
    }

    pub fn settle(&mut self) -> X<()> {
        if self.settling {
            return Ok(());
        }
        self.settling = true;
        let r = self.settle_inner();
        self.settling = false;
        r
    }

    fn settle_inner(&mut self) -> X<()> {
        for _ in 0..self.cfg.settle_rounds {
            self.expire_untils()?;
            let fired = self.check_watchers(false)?;
            if fired.is_empty() {
                return Ok(());
            }
            for (_, _, wref, obj, loc) in fired {
                match wref {
                    WRef::Trig(tr) => {
                        if self.may_run(&tr, &obj)? {
                            let mut fr = Frame { locals: loc, self_obj: obj, lets: vec![] };
                            self.exec_block(&tr.body, &mut fr)?;
                        }
                    }
                    WRef::Scene(sc) => {
                        let n = self.pending.len();
                        self.pending.push((sc.priority, n, sc, vec![]));
                    }
                }
            }
            self.process_events()?;
        }
        err(format!("`whenever` triggers keep firing each other ({} rounds); is there a loop?", self.cfg.settle_rounds), 0)
    }

    pub fn run(&mut self) -> Result<(), LeyError> {
        let max = self.cfg.scenes;
        match self.run_inner(max) {
            Ok(()) => Ok(()),
            Err(Sig::Err(e)) => Err(e),
            Err(Sig::Reload) => Ok(()),
            Err(_) => Err(LeyError::new("`return`, `continue` or `finish_game` was used where it cannot be", 0)),
        }
    }

    fn run_inner(&mut self, max_scenes: i64) -> X<()> {
        let mut first = true;
        if !self.cfg.title.is_empty() {
            let by = if self.cfg.author.is_empty() { String::new() } else { format!(" by {}", self.cfg.author) };
            self.say(format!("== {}{} ==", self.cfg.title, by))?;
        }
        self.check_watchers(true)?;
        self.process_events()?;
        self.settle()?;
        while !self.finished {
            if self.scene_count >= max_scenes {
                self.stop = Some("runaway".into());
                break;
            }
            if !first {
                let adv = std::mem::replace(&mut self.cost, 0);
                for _ in 0..adv.max(0) {
                    self.tick_no += 1;
                    self.eff_dirty = true;
                    self.run_tick_rules()?;
                    self.run_due()?;
                    self.settle()?;
                }
            }
            first = false;
            self.drain(max_scenes)?;
            if self.finished {
                break;
            }
            if !self.step()? {
                break;
            }
            self.drain(max_scenes)?;
        }
        if self.finished {
            self.stop = Some("finished".into());
        }
        Ok(())
    }
}

fn num_to_f(n: &Num) -> f64 {
    match n { Num::I(i) => *i as f64, Num::F(f) => *f }
}

fn num_str(n: &Num) -> String {
    match n { Num::I(i) => i.to_string(), Num::F(f) => fmt_float(*f) }
}

pub fn match_one(pattern: &Value, v: &Value) -> bool {
    if let Value::Range(a, b) = pattern {
        return match v {
            Value::Int(i) => *a <= *i && *i <= b - 1,
            Value::Float(f) | Value::Pct(f) => (*a as f64) <= *f && *f <= (*b - 1) as f64,
            _ => false,
        };
    }
    py_eq(pattern, v)
}

pub fn set_index(o: &Value, k: Value, v: Value, line: usize) -> X<()> {
    let int_of = |v: &Value| as_int(v);
    match o {
        Value::Dict(d) => {
            if d.borrow_mut().insert(k.clone(), v).is_none() {
                return err(format!("cannot look up {} here", fmt(&k)), line);
            }
            Ok(())
        }
        Value::List(l) => {
            let n = l.borrow().len();
            match int_of(&k) {
                Some(i) => {
                    let j = if i < 0 { i + n as i64 } else { i };
                    if j >= 0 && (j as usize) < n {
                        l.borrow_mut()[j as usize] = v;
                        Ok(())
                    } else {
                        missing(format!("position {} is outside this list (it has {} items)", fmt(&k), n), line)
                    }
                }
                None => err(format!("cannot look up {} here", fmt(&k)), line),
            }
        }
        Value::Grid(g) => {
            let mut g = g.borrow_mut();
            if let Value::Tuple(t) = &k {
                if t.len() == 2 {
                    if let (Some(x), Some(y)) = (int_of(&t[0]), int_of(&t[1])) {
                        if x >= 0 && x < g.w && y >= 0 && y < g.h {
                            let w = g.w;
                            g.cells[(y * w + x) as usize] = v;
                            return Ok(());
                        }
                        return missing(format!("position {} is outside this list (it has {} items)", fmt(&k), g.w * g.h), line);
                    }
                }
            }
            err(format!("cannot look up {} here", fmt(&k)), line)
        }
        _ => err(format!("cannot look up {} here", fmt(&k)), line),
    }
}

#[allow(dead_code)]
fn unused(_: HashMap<u8, u8>) {}

fn expr_line(e: &Expr) -> usize {
    match e {
        Expr::Name(_, l) | Expr::Attr(_, _, l) | Expr::Index(_, _, l) | Expr::Slice(_, _, _, l) | Expr::Call(_, _, l) => *l,
        Expr::Bin(_, _, _, l) | Expr::Neg(_, l) | Expr::Not(_, l) | Expr::Compare(_, _, _, l) | Expr::Range(_, _, l) | Expr::PctOf(_, _, l) => *l,
        _ => 0,
    }
}

fn stmt_line(s: &Stmt) -> usize {
    match s {
        Stmt::Narrate(t) | Stmt::Todo(t) => t.line,
        Stmt::Assign(a) => a.line,
        Stmt::ExprStmt(e) => expr_line(e),
        Stmt::CallScene { line, .. } | Stmt::Fire { line, .. } | Stmt::Force { line, .. } | Stmt::Takes { line, .. } => *line,
        Stmt::ForEach { line, .. } | Stmt::Hub { line, .. } | Stmt::After { line, .. } | Stmt::GainItem { line, .. } => *line,
        Stmt::Repeat { line, .. } | Stmt::While { line, .. } => *line,
        _ => 0,
    }
}

/// Why an option is locked, in a few words: `needs "key" in bag` says `needs key`.
fn lock_reason(cond: &Expr) -> String {
    if let Expr::Compare("in", l, _, _) = cond {
        if let Expr::Text(t) = &**l {
            if t.parts.iter().all(|p| matches!(p, Part::Lit(_))) {
                let s: String = t.parts.iter().map(|p| if let Part::Lit(x) = p { x.as_str() } else { "" }).collect();
                return format!("needs {}", s);
            }
        }
    }
    "locked".to_string()
}

/// Typed answers are only ever text: never run, never read as a template. Control characters (terminal escape codes,
/// backspaces), invisible direction-changing characters and over-long lines are removed. Mirror of `clean_answer` in interp.py.
pub fn clean_answer(text: &str, limit: usize) -> String {
    let kept: String = text
        .chars()
        .filter(|c| {
            let u = *c as u32;
            !c.is_control() && !((0x200B..0x2010).contains(&u) || (0x202A..0x202F).contains(&u) || (0x2060..0x2065).contains(&u) || (0x2066..0x206A).contains(&u) || u == 0xFEFF)
        })
        .collect();
    kept.trim().chars().take(limit).collect()
}
