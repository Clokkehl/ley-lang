//! The standard library: built-in functions and the operations on lists, sets, maps, stacks and the rest.
//! Port of the bottom of proto/ley_proto/interp.py. Errors read exactly the same.
use crate::interp::*;
use crate::rng::{cos as rng_cos, exp as rng_exp, ln as rng_ln};
use crate::value::*;
use crate::LeyError;
use crate::ast::FnDecl;
use std::rc::Rc;

pub const TWO_PI: f64 = 6.283185307179586;

pub const BUILTIN_NAMES: &[&str] = &[
    "tick", "elapsed", "every_nth", "count", "any", "all", "none", "average", "median", "sorted", "rand", "bell", "normal",
    "poisson", "exponential", "triangle", "rand_low", "rand_high", "plural", "article", "the", "join_and", "join_or", "words",
    "ordinal", "check", "check_chance", "scenes", "roll", "random_int", "chance", "weighted_pick", "length", "min", "max",
    "clamp", "round", "abs", "floor", "ceil", "sum", "sqrt", "pow", "upper", "lower", "capitalize", "trim", "replace",
    "starts_with", "ends_with", "split", "join", "text", "int", "double", "related", "assert", "type_of", "set", "stack",
    "queue", "deque", "pqueue", "counter", "grid", "who_knows", "tell", "act", "best_action", "scores", "achieve", "achieved",
    "achievements", "ask", "choose_pronouns", "choose", "sheet", "picked", "picked_number", "achievement_points", "bar", "ln", "log", "next_value", "previous_value", "restart_game", "ask_number", "checkpoint",
];

pub fn is_builtin(n: &str) -> bool {
    BUILTIN_NAMES.contains(&n)
}

type Kw = [(String, Value)];

fn kw<'a>(k: &'a Kw, name: &str) -> Option<&'a Value> {
    k.iter().find(|(n, _)| n == name).map(|(_, v)| v)
}

fn arg<'a>(a: &'a [Value], i: usize, line: usize, what: &str) -> X<&'a Value> {
    a.get(i).ok_or_else(|| Sig::Err(LeyError::new(format!("`{}` needs more values than it was given", what), line)))
}

fn int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

fn num(v: &Value, line: usize, what: &str) -> X<f64> {
    as_num(v).ok_or_else(|| Sig::Err(LeyError::new(format!("`{}` needs a number, not {}", what, fmt(v)), line)))
}

fn string(v: &Value, line: usize, what: &str) -> X<Rc<str>> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        _ => err(format!("`{}` needs text, not {}", what, fmt(v)), line),
    }
}

fn fl(x: f64) -> Value {
    Value::Float(x)
}

/// `v` as a Python int when both are ints, else a float: for results like rand(lo, hi)
fn items_arg(a: &[Value], line: usize, what: &str) -> X<Vec<Value>> {
    if a.len() != 1 {
        return err(format!("`{}` takes one list or query, for example `{}(n in Npc where n.mood < 20)`", what, what), line);
    }
    match &a[0] {
        Value::Dict(d) => Ok(d.borrow().iter().map(|(k, v)| tuple_v(vec![k.clone(), v.clone()])).collect()),
        v => iterate(v).map_err(|_| Sig::Err(LeyError::new(format!("`{}` needs a list or query, not {}", what, fmt(v)), line))),
    }
}

fn sum_values(items: &[Value], line: usize) -> X<Value> {
    let mut total = Value::Int(0);
    for x in items {
        total = binop('+', &total, x, line)?;
    }
    Ok(total)
}

fn cmp_or_err(a: &Value, b: &Value, line: usize) -> X<std::cmp::Ordering> {
    match py_cmp(a, b) {
        Ok(Some(o)) => Ok(o),
        Ok(None) => Ok(std::cmp::Ordering::Equal),
        Err(()) => err(format!("cannot compare {} with {}", fmt(a), fmt(b)), line),
    }
}

fn stable_sort(items: &mut Vec<Value>, rev: bool, line: usize) -> X<()> {
    let mut failure = None;
    items.sort_by(|a, b| {
        let o = match py_cmp(a, b) {
            Ok(Some(o)) => o,
            Ok(None) => std::cmp::Ordering::Equal,
            Err(()) => {
                failure = Some(LeyError::new(format!("cannot compare {} with {}", fmt(a), fmt(b)), line));
                std::cmp::Ordering::Equal
            }
        };
        if rev { o.reverse() } else { o }
    });
    match failure { Some(e) => Err(Sig::Err(e)), None => Ok(()) }
}

fn best(a: &[Value], k: &Kw, line: usize, which: i32) -> X<Value> {
    let name = if which > 0 { "max" } else { "min" };
    let pick_plain = |items: &[Value]| -> X<Value> {
        let mut b = items[0].clone();
        for x in &items[1..] {
            let o = cmp_or_err(x, &b, line)?;
            if (which > 0 && o == std::cmp::Ordering::Greater) || (which < 0 && o == std::cmp::Ordering::Less) {
                b = x.clone();
            }
        }
        Ok(b)
    };
    if a.len() == 1 {
        let items: Vec<Value> = match &a[0] {
            Value::Dict(d) => d.borrow().keys(),
            v => iterate(v).map_err(|_| Sig::Err(LeyError::new(format!("`{}` needs a list or query, not {}", name, fmt(v)), line)))?,
        };
        if items.is_empty() {
            if let Some(d) = kw(k, "default") {
                return Ok(d.clone());
            }
            return missing(format!("`{}` of nothing: the list or query is empty. Give a fallback with `{}(..., default=0)`", name, name), line);
        }
        if let Value::QList(q) = &a[0] {
            if let Some(keys) = &q.keys {
                let mut b = 0;
                for i in 1..items.len() {
                    let (x, y) = (num(&keys[i], line, name)?, num(&keys[b], line, name)?);
                    if (x - y) * which as f64 > 0.0 {
                        b = i;
                    }
                }
                return Ok(items[b].clone());
            }
        }
        return pick_plain(&items);
    }
    if a.is_empty() {
        return err(format!("`{}` needs at least one value", name), line);
    }
    pick_plain(a)
}

fn normal(g: &mut Game, mean: f64, sd: f64) -> f64 {
    let r = g.rngs.get_mut("dice").unwrap();
    let (u1, u2) = (1.0 - r.random(), r.random());
    mean + sd * (-2.0 * rng_ln(u1)).sqrt() * rng_cos(TWO_PI * u2)
}

fn rand_pair(g: &mut Game, a: &[Value], line: usize) -> X<Value> {
    if a.len() != 2 {
        return err("`rand(low, high)` needs two numbers, for example `rand(1, 6)`", line);
    }
    let (lo, hi) = (&a[0], &a[1]);
    let (l, h) = (num(lo, line, "rand")?, num(hi, line, "rand")?);
    if l > h {
        return err(format!("`rand({}, {})`: the low end is higher than the high end", fmt(lo), fmt(hi)), line);
    }
    if let (Value::Int(x), Value::Int(y)) = (lo, hi) {
        return Ok(Value::Int(g.rngs.get_mut("dice").unwrap().randint(*x, *y)));
    }
    Ok(fl(l + (h - l) * g.rngs.get_mut("dice").unwrap().random()))
}

fn to_number(is_int: bool, a: &[Value], line: usize) -> X<Value> {
    let v = arg(a, 0, line, if is_int { "int" } else { "double" })?;
    if is_int {
        if let Value::Float(f) | Value::Pct(f) = v {
            if *f != f.trunc() {
                return err(format!("`int({})` would have to throw away the part after the point. Say which way: `round(...)`, `floor(...)` or `ceil(...)`", fmt(v)), line);
            }
        }
    }
    let fail = || {
        let what = if is_int { "a whole number" } else { "a number" };
        let extra = if is_int { "; for a number with a point use `double(...)`, then `round(...)`" } else { "" };
        Sig::Err(LeyError::new(format!("cannot turn {} into {}{}", fmt(v), what, extra), line))
    };
    match v {
        Value::Bool(b) => Ok(if is_int { Value::Int(*b as i64) } else { fl(*b as i64 as f64) }),
        Value::Int(i) => Ok(if is_int { Value::Int(*i) } else { fl(*i as f64) }),
        Value::Float(f) | Value::Pct(f) => Ok(if is_int { Value::Int(*f as i64) } else { fl(*f) }),
        Value::Str(s) => {
            let t = s.trim();
            if is_int {
                let body = t.strip_prefix('-').or_else(|| t.strip_prefix('+')).unwrap_or(t);
                if body.is_empty() || !body.chars().all(|c| c.is_ascii_digit()) {
                    return Err(fail());
                }
                t.parse::<i64>().map(Value::Int).map_err(|_| fail())
            } else {
                match t.to_lowercase().as_str() {
                    "inf" | "+inf" | "infinity" => Ok(fl(f64::INFINITY)),
                    "-inf" | "-infinity" => Ok(fl(f64::NEG_INFINITY)),
                    "nan" => Ok(fl(f64::NAN)),
                    _ => {
                        if t.chars().any(|c| c.is_alphabetic() && c != 'e' && c != 'E') {
                            return Err(fail());
                        }
                        t.parse::<f64>().map(fl).map_err(|_| fail())
                    }
                }
            }
        }
        _ => Err(fail()),
    }
}

const ONES: [&str; 20] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen",
    "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: [&str; 10] = ["_", "_", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

fn words(n: i64) -> String {
    if n < 0 {
        return format!("minus {}", words(-n));
    }
    if n < 20 {
        return ONES[n as usize].to_string();
    }
    if n < 100 {
        return format!("{}{}", TENS[(n / 10) as usize], if n % 10 != 0 { format!("-{}", ONES[(n % 10) as usize]) } else { String::new() });
    }
    if n < 1000 {
        return format!("{} hundred{}", ONES[(n / 100) as usize], if n % 100 != 0 { format!(" and {}", words(n % 100)) } else { String::new() });
    }
    if n < 1_000_000 {
        return format!("{} thousand{}", words(n / 1000), if n % 1000 != 0 { format!(" {}", words(n % 1000)) } else { String::new() });
    }
    n.to_string()
}

fn join_words(items: &[Value], word: &str) -> String {
    let items: Vec<String> = items.iter().map(fmt).collect();
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} {} {}", items[..n - 1].join(", "), word, items[n - 1]),
    }
}

fn knows_set(o: &Value, line: usize, what: &str) -> X<Rf<Dict>> {
    if let Value::Obj(ob) = o {
        if let Some(Value::Set(s)) = ob.get("knows") {
            return Ok(s);
        }
    }
    err(format!("`{}` needs an entity with a `knows` set, not {}", what, fmt(o)), line)
}

fn obj_fn(g: &Game, o: &Rc<Obj>, name: &str) -> Option<Rc<FnDecl>> {
    let mut func = g.types[&*o.typ].fns.get(name).cloned();
    if func.is_none() {
        for tn in o.extra.borrow().iter() {
            if let Some(x) = g.traits[tn].fns.iter().find(|x| x.name == name) {
                func = Some(x.clone());
                break;
            }
        }
    }
    func
}

/// Every `want_<name>()` of an entity with its score, sorted by name.
fn wants(g: &mut Game, o: &Value, line: usize, what: &str) -> X<(Rc<Obj>, Vec<(String, Value)>)> {
    let ob = match o {
        Value::Obj(ob) => ob.clone(),
        _ => return err(format!("`{}` needs an entity, not {}", what, fmt(o)), line),
    };
    let mut names: Vec<String> = g.types[&*ob.typ].fns.keys().filter(|n| n.starts_with("want_")).cloned().collect();
    for tn in ob.extra.borrow().iter() {
        for x in &g.traits[tn].fns {
            if x.name.starts_with("want_") && !names.contains(&x.name) {
                names.push(x.name.clone());
            }
        }
    }
    names.sort();
    let mut out = vec![];
    for n in names {
        let act = format!("do_{}", &n[5..]);
        if obj_fn(g, &ob, &act).is_none() {
            return err(format!("`{}` has no matching `{}` to carry the action out", n, act), line);
        }
        let f = obj_fn(g, &ob, &n).unwrap();
        let s = g.call_fn(&f, vec![], vec![], Frame::with_self(ob.clone()), line)?;
        if !matches!(s, Value::Int(_) | Value::Float(_)) {
            return err(format!("`{}` must give a number (higher means more wanted; 0 or less means not now), not {}", n, fmt(&s)), line);
        }
        out.push((n[5..].to_string(), s));
    }
    Ok((ob, out))
}

fn best_of(scores: &[(String, Value)]) -> String {
    let mut best: Option<(&String, f64)> = None;
    for (n, s) in scores {
        let v = match s {
            Value::Int(i) => *i as f64,
            Value::Float(f) => *f,
            _ => 0.0,
        };
        if v > 0.0 && best.map_or(true, |(_, b)| v > b) {
            best = Some((n, v));
        }
    }
    best.map(|(n, _)| n.clone()).unwrap_or_default()
}

fn ach_name(g: &Game, a: &[Value], line: usize, what: &str) -> X<String> {
    let n = match a {
        [Value::Str(s)] => s.to_string(),
        _ => return err(format!("`{}(\"name\")` takes the name of an achievement", what), line),
    };
    if !g.cfg.achievements.iter().any(|(k, _)| *k == n) {
        if g.cfg.achievements.is_empty() {
            return err(format!("no achievement called \"{}\"; declare it as `{} = \"what it is for\"` under [achievements] in ley.toml", n, n), line);
        }
        let pool: Vec<String> = g.cfg.achievements.iter().map(|(k, _)| k.clone()).collect();
        return err(format!("no achievement called \"{}\" is declared in ley.toml; {}", n, g.hint(&n, &pool)), line);
    }
    Ok(n)
}

fn new_builtins(g: &mut Game, name: &str, a: &[Value], line: usize) -> X<Value> {
    let one = |sig: &str| err::<Value>(format!("`{}` takes one entity", sig), line);
    match name {
        "who_knows" => {
            if a.len() != 1 {
                return err("`who_knows(fact)` takes one fact", line);
            }
            let mut out = vec![];
            for ob in &g.inst_order {
                if let Some(Value::Set(s)) = ob.get("knows") {
                    if s.borrow().contains(&a[0]) {
                        out.push(Value::Obj(ob.clone()));
                    }
                }
            }
            Ok(list_v(out))
        }
        "tell" => {
            if a.len() != 3 {
                return err("`tell(speaker, listener, fact)` takes three values", line);
            }
            let sp = knows_set(&a[0], line, "tell")?;
            let li = knows_set(&a[1], line, "tell")?;
            if !sp.borrow().contains(&a[2]) || li.borrow().contains(&a[2]) {
                return Ok(Value::Bool(false));
            }
            li.borrow_mut().insert(a[2].clone(), Value::None);
            Ok(Value::Bool(true))
        }
        "scores" | "best_action" | "act" => {
            if a.len() != 1 {
                return one(&format!("{}(who)", name));
            }
            let (ob, sc) = wants(g, &a[0], line, name)?;
            if name == "scores" {
                return Ok(list_v(sc.into_iter().map(|(n, s)| tuple_v(vec![str_v(n), s])).collect()));
            }
            let best = best_of(&sc);
            if name == "act" && !best.is_empty() {
                let f = obj_fn(g, &ob, &format!("do_{}", best)).unwrap();
                g.call_fn(&f, vec![], vec![], Frame::with_self(ob.clone()), line)?;
            }
            Ok(str_v(best))
        }
        "achieve" => {
            let n = ach_name(g, a, line, "achieve")?;
            if g.unlocked.contains(&n) {
                return Ok(Value::Bool(false));
            }
            g.unlocked.push(n.clone());
            let d = g.cfg.achievements.iter().find(|(k, _)| *k == n).unwrap().1.clone();
            let (title, points) = match g.cfg.ach_meta.iter().find(|m| m.0 == n) {
                Some(m) => (m.1.clone(), m.2),
                None => (n.clone(), 0),
            };
            let tail = if points != 0 { format!(" (+{})", points) } else { String::new() };
            g.say(format!("** Achievement unlocked: {} - {}{}", title, d, tail))?;
            Ok(Value::Bool(true))
        }
        "achieved" => {
            let n = ach_name(g, a, line, "achieved")?;
            Ok(Value::Bool(g.unlocked.contains(&n)))
        }
        _ => Ok(list_v(g.unlocked.iter().map(|n| str_v(n.as_str())).collect())),
    }
}

/// Does `w` take "an" in front of it? Goes by how the word sounds. Mirror of `uses_an` in interp.py.
pub fn uses_an(w: &str) -> bool {
    let s = w.trim_start_matches(|c: char| !c.is_alphanumeric());
    let Some(first) = s.chars().next() else { return false };
    if first.is_ascii_digit() {
        let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        return d.starts_with('8') || d == "11" || d == "18";
    }
    let t: String = s.chars().take_while(|c| c.is_alphabetic()).collect();
    let rest = &s[t.len()..];
    let tn = t.chars().count();
    if tn == 1 && (rest.is_empty() || "-'.)".contains(rest.chars().next().unwrap())) {
        return "aefhilmnorsx".contains(t.to_lowercase().as_str());
    }
    if (2..=3).contains(&tn) && t.chars().all(|c| c.is_uppercase()) {
        return "AEFHILMNORSX".contains(t.chars().next().unwrap());
    }
    let low = t.to_lowercase();
    let starts = |ps: &[&str]| ps.iter().any(|p| low.starts_with(p));
    if starts(&["hour", "honest", "honor", "honour", "heir"]) {
        return true;
    }
    if low.starts_with("uni") && !matches!(low.chars().nth(3), Some('m') | Some('n') | Some('d')) {
        return false;
    }
    if starts(&["eu", "ew", "one", "once", "ubiq", "use", "usu", "uten", "utop", "util", "uku", "ura", "uri", "uro"]) {
        return false;
    }
    matches!(low.chars().next(), Some('a' | 'e' | 'i' | 'o' | 'u'))
}

pub fn call_builtin(g: &mut Game, name: &str, a: &[Value], k: &Kw, line: usize) -> X<Value> {
    match name {
        "who_knows" | "tell" | "scores" | "best_action" | "act" | "achieve" | "achieved" | "achievements" => new_builtins(g, name, a, line),
        "ask" => {
            let bad = || err::<Value>("`ask(\"question\")` takes the question to show, and optionally a list of sample answers for automatic players", line);
            let prompt = match a.first() {
                Some(Value::Str(s)) if a.len() <= 2 => s.to_string(),
                _ => return bad(),
            };
            let mut samples: Vec<String> = ["Alex", "Sam", "Robin", "Jo"].iter().map(|s| s.to_string()).collect();
            if a.len() == 2 {
                let ok = match &a[1] {
                    Value::List(l) => {
                        let items = l.borrow();
                        let v: Vec<String> = items.iter().filter_map(|x| if let Value::Str(s) = x { if !s.is_empty() { Some(s.to_string()) } else { None } } else { None }).collect();
                        if v.is_empty() || v.len() != items.len() { None } else { Some(v) }
                    }
                    _ => None,
                };
                match ok {
                    Some(v) => samples = v,
                    None => return err("the second part of `ask` is a list of sample answers (text), for automatic players", line),
                }
            }
            let blank = matches!(kw(k, "allow_blank"), Some(Value::Bool(true)));
            Ok(str_v(g.ask_text(&prompt, &samples, blank)?))
        }
        "choose" => {
            let prompt = match a.get(1) {
                Some(Value::Str(s)) if a.len() == 2 || a.len() == 3 => s.to_string(),
                _ => return err("`choose(items, \"question\")` takes a list of things to pick from and the question to show (and optionally a list of labels)", line),
            };
            if !matches!(a[0], Value::List(_) | Value::Set(_)) {
                return err("`choose` needs a list or set of things to pick from, for example `choose([d for d in District], \"Where do you live?\")`", line);
            }
            let items = g.source_items(&a[0], line)?;
            if items.is_empty() {
                return err("`choose` was given nothing to pick from", line);
            }
            let labels: Vec<String> = if a.len() == 3 {
                let bad = || Sig::Err(LeyError::new("the labels given to `choose` must be a list of text, one for each item", line));
                match &a[2] {
                    Value::List(l) => {
                        let l = l.borrow();
                        if l.len() != items.len() { return Err(bad()); }
                        let mut v = vec![];
                        for x in l.iter() {
                            match x { Value::Str(s) => v.push(s.to_string()), _ => return Err(bad()) }
                        }
                        v
                    }
                    _ => return Err(bad()),
                }
            } else {
                let mut v = vec![];
                for x in &items {
                    match x {
                        Value::Str(s) => v.push(s.to_string()),
                        Value::Obj(o) => match o.get("name") {
                            Some(Value::Str(s)) => v.push(s.to_string()),
                            _ => return err("`choose` shows each item as text, or by its `name` field. Give a list of text, or of characters/places with a `name`, or give your own labels as a third list", line),
                        },
                        _ => return err("`choose` shows each item as text, or by its `name` field. Give a list of text, or of characters/places with a `name`, or give your own labels as a third list", line),
                    }
                }
                v
            };
            g.say(prompt)?;
            let k = g.choose_option(&labels)?;
            Ok(items[k].clone())
        }
        "ask_number" => {
            let bad = || err::<Value>("`ask_number(\"question\", lowest, highest)` takes the question and the two whole numbers the answer must lie between", line);
            if a.len() != 3 {
                return bad();
            }
            let (q, lo, hi) = match (&a[0], &a[1], &a[2]) {
                (Value::Str(s), Value::Int(lo), Value::Int(hi)) => (s.to_string(), *lo, *hi),
                _ => return bad(),
            };
            if lo > hi {
                return err(format!("`ask_number`: the lowest number ({}) is above the highest ({})", lo, hi), line);
            }
            let samples = vec![lo.to_string(), ((lo + hi).div_euclid(2)).to_string(), hi.to_string()];
            loop {
                let text = g.ask_text(&q, &samples, false)?;
                if let Ok(n) = text.trim().parse::<i64>() {
                    if n >= lo && n <= hi {
                        return Ok(Value::Int(n));
                    }
                }
                g.say(format!("  Please type a whole number from {} to {}.", lo, hi))?;
            }
        }
        "checkpoint" => {
            match a.first() {
                Some(Value::Str(s)) if a.len() == 1 && !s.is_empty() => {
                    let s = s.to_string();
                    g.checkpoints.retain(|c| c.0 != s);
                    g.checkpoints.push((s, g.choice_log.len(), g.answers_log.len()));
                    Ok(Value::None)
                }
                _ => err("`checkpoint(\"name\")` takes the name of the point; the player can go back to it with `back NAME`", line),
            }
        }
        "restart_game" => {
            if !a.is_empty() {
                return err("`restart_game()` takes nothing; it ends this run and, when a person is playing, starts the story again from the top", line);
            }
            g.restart = true;
            g.ending = Some("(restart)".to_string());
            g.finished = true;
            Err(Sig::Finish)
        }
        "ln" => {
            let x = num(arg(a, 0, line, name)?, line, name)?;
            if a.len() != 1 || x <= 0.0 {
                return err("`ln(x)` takes one number above 0", line);
            }
            Ok(fl(rng_ln(x)))
        }
        "log" => {
            let x = num(arg(a, 0, line, name)?, line, name)?;
            let base = if a.len() == 2 { num(&a[1], line, name)? } else { 10.0 };
            if a.len() > 2 || x <= 0.0 {
                return err("`log(x)` takes a number above 0 (base 10), or `log(x, base)` with a base above 1", line);
            }
            if base <= 1.0 {
                return err("the base of `log` must be above 1", line);
            }
            Ok(fl(rng_ln(x) / rng_ln(base)))
        }
        "next_value" | "previous_value" => {
            let (e, n) = match a {
                [Value::Enum(e, n)] => (e.clone(), n.clone()),
                _ => return err(format!("`{}(value)` takes a value of an enum, for example `{}(Monday)`", name, name), line),
            };
            let decl = match g.enums.get(&*e) {
                Some(d) => d.clone(),
                None => return err("this enum is not known", line),
            };
            let bare = n.rsplit('.').next().unwrap_or(&n).to_string();
            let i = decl.values.iter().position(|v| *v == bare || **v == *n).unwrap_or(0) as i64;
            let len = decl.values.len() as i64;
            let j = (i + if name == "next_value" { 1 } else { -1 }).rem_euclid(len) as usize;
            Ok(Value::Enum(e, decl.values[j].as_str().into()))
        }
        "achievement_points" => {
            let total: i64 = g.unlocked.iter().map(|n| g.cfg.ach_meta.iter().find(|m| m.0 == *n).map(|m| m.2).unwrap_or(0)).sum();
            Ok(Value::Int(total))
        }
        "bar" => {
            let bad = || err::<Value>("`bar(value, most)` or `bar(value, most, width)` draws a bar like [####------]; `most` must be above 0", line);
            if a.len() < 2 || a.len() > 3 {
                return bad();
            }
            let (v, most) = (num(&a[0], line, name)?, num(&a[1], line, name)?);
            let width = if a.len() == 3 { num(&a[2], line, name)? as i64 } else { 10 };
            if most <= 0.0 {
                return bad();
            }
            if width < 1 {
                return err("the width of a `bar` must be at least 1", line);
            }
            let n = round_half_away(v / most * width as f64).clamp(0, width);
            Ok(str_v(format!("[{}{}]", "#".repeat(n as usize), "-".repeat((width - n) as usize))))
        }
        "picked" => {
            if !a.is_empty() {
                return err("`picked()` takes nothing; it gives the label (`\"text\" as label`) of the option the player last picked, or \"\" if it had none", line);
            }
            Ok(Value::Str(g.picked_label.clone().into()))
        }
        "picked_number" => {
            if !a.is_empty() {
                return err("`picked_number()` takes nothing; it gives the position (1, 2, 3...) of the option the player last picked", line);
            }
            Ok(Value::Int(g.picked_n))
        }
        "sheet" => {
            if a.len() > 1 {
                return err("`sheet(who)` takes one character; with nothing in the brackets it shows the player", line);
            }
            let who = match a.first() {
                Some(v) => v.clone(),
                None => match g.instances.get("player") {
                    Some(p) => p.clone(),
                    None => return err("`sheet()` shows the player, but this game has no player. Add `player Hero` (a kind you wrote) near the top, or give a character: `sheet(ann)`", line),
                },
            };
            match who {
                Value::Obj(o) => Ok(str_v(g.stats_text(&o)?)),
                _ => err("`sheet` needs a character or thing, not a plain value", line),
            }
        }
        "choose_pronouns" => {
            let mut a: Vec<Value> = a.to_vec();
            if a.len() == 1 && matches!(a[0], Value::Str(_)) {
                let q = a[0].clone();
                a = vec![g.instances.get("player").cloned().unwrap_or(Value::None), q];
            }
            if a.is_empty() {
                a = vec![g.instances.get("player").cloned().unwrap_or(Value::None)];
            }
            let who = match a.first() {
                Some(Value::Obj(o)) if a.len() <= 2 => o.clone(),
                _ => return err("`choose_pronouns(who)` takes a character that has a `pronouns` field (or nothing, for the player), and optionally the question to show. Without a `player Hero` in the game it needs a character", line),
            };
            if !who.has("pronouns") {
                return err(format!("`{}` has no `pronouns` field. Add `pronouns: text = \"they/them\"` to its kind", fmt(&a[0])), line);
            }
            let q = if a.len() == 2 { fmt(&a[1]) } else { "Which pronouns do you use?".to_string() };
            g.say(q)?;
            let opts: Vec<String> = ["she/her", "he/him", "they/them", "Something else"].iter().map(|s| s.to_string()).collect();
            let j = g.choose_option(&opts)?;
            let val = if j < 3 {
                opts[j].clone()
            } else {
                let mut got = None;
                for _ in 0..5 {
                    let t = g.ask_text("Type your pronouns as five forms, like xe/xem/xyr/xyrs/xemself (add /plural if they take plural verbs, like \"they are\").", &["xe/xem/xyr/xyrs/xemself".to_string()], false)?;
                    if crate::interp::parse_pronouns(&t, 0).is_ok() {
                        got = Some(t);
                        break;
                    }
                    g.say("  That is not five forms with / between them. Try again.".to_string())?;
                }
                match got {
                    Some(t) => t,
                    None => return err("no usable pronouns were typed", line),
                }
            };
            who.set("pronouns", str_v(val.clone()));
            Ok(str_v(val))
        }
        "tick" => Ok(Value::Int(g.tick_no)),
        "elapsed" => {
            let u = string(arg(a, 0, line, name)?, line, name)?;
            let t = g.unit_ticks_line(&u, line)?;
            Ok(Value::Int(g.tick_no.div_euclid(t)))
        }
        "every_nth" => {
            let n = int_of(arg(a, 0, line, name)?).unwrap_or(0);
            if n == 0 {
                return err("division by zero", line);
            }
            Ok(Value::Bool((g.tick_no + g.cfg.start).rem_euclid(n) == 0))
        }
        "count" => Ok(Value::Int(items_arg(a, line, name)?.len() as i64)),
        "any" => {
            let items = items_arg(a, line, name)?;
            Ok(Value::Bool(if matches!(a[0], Value::QList(_)) { !items.is_empty() } else { items.iter().any(truthy) }))
        }
        "none" => {
            let items = items_arg(a, line, name)?;
            Ok(Value::Bool(if matches!(a[0], Value::QList(_)) { items.is_empty() } else { !items.iter().any(truthy) }))
        }
        "all" => {
            let items = items_arg(a, line, name)?;
            Ok(Value::Bool(match &a[0] {
                Value::QList(q) => items.len() == q.total,
                _ => items.iter().all(truthy),
            }))
        }
        "average" => {
            let items = items_arg(a, line, name)?;
            if items.is_empty() {
                if let Some(d) = kw(k, "default") {
                    return Ok(d.clone());
                }
                return missing("`average` of nothing: the list is empty. Give a fallback with `average(..., default=0)`", line);
            }
            let total = sum_values(&items, line)?;
            Ok(binop('/', &total, &Value::Int(items.len() as i64), line)?)
        }
        "median" => {
            let mut items = items_arg(a, line, name)?;
            stable_sort(&mut items, false, line)?;
            if items.is_empty() {
                return missing("`median` of nothing: the list is empty", line);
            }
            let m = items.len() / 2;
            if items.len() % 2 == 1 {
                Ok(items[m].clone())
            } else {
                let s = binop('+', &items[m - 1], &items[m], line)?;
                Ok(binop('/', &s, &Value::Int(2), line)?)
            }
        }
        "sorted" => {
            let c = arg(a, 0, line, name)?;
            let items = iterate(c).map_err(|_| Sig::Err(LeyError::new(format!("`sorted` needs a list, not {}", fmt(c)), line)))?;
            let rev = kw(k, "reverse").map(truthy).unwrap_or(false);
            if let Value::QList(q) = c {
                if let Some(keys) = &q.keys {
                    let mut idx: Vec<usize> = (0..items.len()).collect();
                    let mut failure = None;
                    idx.sort_by(|&x, &y| {
                        let o = match py_cmp(&keys[x], &keys[y]) {
                            Ok(Some(o)) => o,
                            Ok(None) => std::cmp::Ordering::Equal,
                            Err(()) => {
                                failure = Some(LeyError::new("cannot compare these sort keys", line));
                                std::cmp::Ordering::Equal
                            }
                        };
                        if rev { o.reverse() } else { o }
                    });
                    if let Some(e) = failure {
                        return Err(Sig::Err(e));
                    }
                    return Ok(list_v(idx.into_iter().map(|i| items[i].clone()).collect()));
                }
            }
            let mut items = items;
            stable_sort(&mut items, rev, line)?;
            Ok(list_v(items))
        }
        "rand" => rand_pair(g, a, line),
        "bell" => {
            if a.len() != 2 || num(&a[0], line, name)? > num(&a[1], line, name)? {
                return err("`bell(low, high)` needs two numbers, low first, for example `bell(1, 100)`", line);
            }
            let (lo, hi) = (num(&a[0], line, name)?, num(&a[1], line, name)?);
            let mut v = (lo + hi) / 2.0;
            for _ in 0..100 {
                let x = normal(g, (lo + hi) / 2.0, (hi - lo) / 6.0);
                if lo - 0.5 <= x && x <= hi + 0.5 {
                    v = x;
                    break;
                }
            }
            if let (Value::Int(l), Value::Int(h)) = (&a[0], &a[1]) {
                return Ok(Value::Int((*l).max((*h).min(round_half_away(v)))));
            }
            Ok(fl(lo.max(hi.min(v))))
        }
        "normal" => {
            if a.len() != 2 || num(&a[1], line, name)? < 0.0 {
                return err("`normal(mean, spread)` needs an average and a spread of 0 or more", line);
            }
            let v = normal(g, num(&a[0], line, name)?, num(&a[1], line, name)?);
            if is_int_v(&a[0]) && is_int_v(&a[1]) { Ok(Value::Int(round_half_away(v))) } else { Ok(fl(v)) }
        }
        "poisson" => {
            if a.len() != 1 || num(&a[0], line, name)? < 0.0 || num(&a[0], line, name)? > 500.0 {
                return err("`poisson(average)` needs an average between 0 and 500", line);
            }
            let limit = rng_exp(-num(&a[0], line, name)?);
            let (mut n, mut p) = (0i64, 1.0f64);
            loop {
                p *= g.rngs.get_mut("dice").unwrap().random();
                if p <= limit {
                    return Ok(Value::Int(n));
                }
                n += 1;
            }
        }
        "exponential" => {
            if a.len() != 1 || num(&a[0], line, name)? <= 0.0 {
                return err("`exponential(average)` needs an average above 0", line);
            }
            let m = num(&a[0], line, name)?;
            Ok(fl(-m * rng_ln(1.0 - g.rngs.get_mut("dice").unwrap().random())))
        }
        "triangle" => {
            let ok = a.len() == 3 && {
                let (l, h, m) = (num(&a[0], line, name)?, num(&a[1], line, name)?, num(&a[2], line, name)?);
                l <= m && m <= h
            };
            if !ok {
                return err("`triangle(low, high, likeliest)` needs low <= likeliest <= high", line);
            }
            let (lo, hi, mode) = (num(&a[0], line, name)?, num(&a[1], line, name)?, num(&a[2], line, name)?);
            let u = g.rngs.get_mut("dice").unwrap().random();
            let c = if hi > lo { (mode - lo) / (hi - lo) } else { 0.0 };
            let v = if u < c { lo + (u * (hi - lo) * (mode - lo)).sqrt() } else { hi - ((1.0 - u) * (hi - lo) * (hi - mode)).sqrt() };
            if a.iter().all(is_int_v) { Ok(Value::Int(round_half_away(v))) } else { Ok(fl(v)) }
        }
        "rand_low" | "rand_high" => {
            let x = rand_pair(g, a, line)?;
            let y = rand_pair(g, a, line)?;
            let o = cmp_or_err(&y, &x, line)?;
            let take_y = if name == "rand_low" { o == std::cmp::Ordering::Less } else { o == std::cmp::Ordering::Greater };
            Ok(if take_y { y } else { x })
        }
        "plural" => {
            if a.len() != 2 && a.len() != 3 {
                return err("`plural(count, \"word\")` or `plural(count, \"mouse\", \"mice\")`", line);
            }
            let word = string(&a[1], line, name)?;
            if py_eq(&a[0], &Value::Int(1)) {
                return Ok(a[1].clone());
            }
            if a.len() == 3 {
                return Ok(a[2].clone());
            }
            let w: &str = &word;
            let cs: Vec<char> = w.chars().collect();
            let out = if ["s", "x", "z", "ch", "sh"].iter().any(|e| w.ends_with(e)) {
                format!("{}es", w)
            } else if w.ends_with('y') && cs.len() > 1 && !"aeiou".contains(cs[cs.len() - 2]) {
                format!("{}ies", &w[..w.len() - 1])
            } else {
                format!("{}s", w)
            };
            Ok(str_v(out))
        }
        "article" => {
            let w = string(arg(a, 0, line, name)?, line, name)?;
            Ok(str_v(format!("{}{}", if uses_an(&w) { "an " } else { "a " }, w)))
        }
        "the" => Ok(str_v(format!("the {}", string(arg(a, 0, line, name)?, line, name)?))),
        "join_and" | "join_or" => {
            let c = arg(a, 0, line, name)?;
            let items = iterate(c).map_err(|_| Sig::Err(LeyError::new(format!("`{}` needs a list", name), line)))?;
            Ok(str_v(join_words(&items, if name == "join_and" { "and" } else { "or" })))
        }
        "words" => match arg(a, 0, line, name)? {
            Value::Int(n) => Ok(str_v(words(*n))),
            Value::Bool(b) => Ok(str_v(words(*b as i64))),
            _ => err("`words(n)` needs a whole number", line),
        },
        "ordinal" => match int_of(arg(a, 0, line, name)?) {
            Some(n) => {
                let m = n.rem_euclid(100);
                let suf = if (10..=20).contains(&m) { "th" } else { match n.rem_euclid(10) { 1 => "st", 2 => "nd", 3 => "rd", _ => "th" } };
                Ok(str_v(format!("{}{}", n, suf)))
            }
            None => err("`ordinal(n)` needs a whole number", line),
        },
        "check_chance" | "check" => {
            if a.len() != 2 {
                return err("`check_chance(skill, difficulty)` needs two numbers", line);
            }
            let mut skill = match &a[0] {
                Value::List(_) | Value::QList(_) => {
                    let items = iterate(&a[0]).ok().unwrap();
                    if items.is_empty() {
                        return err("`max` of nothing", line);
                    }
                    best(&[a[0].clone()], k, line, 1)?
                }
                v => v.clone(),
            };
            if let Some(b) = kw(k, "bonus") {
                skill = binop('+', &skill, b, line)?;
            }
            let (s, d) = (num(&skill, line, name)?, num(&a[1], line, name)?);
            let pct = if g.cfg.check_model == "d20" {
                let need = d - s;
                let wins = 0.0f64.max(20.0f64.min(21.0 - need));
                (wins * 5.0) as i64
            } else {
                (5.0f64.max(95.0f64.min(50.0 + (s - d) * 5.0))) as i64
            };
            if name == "check_chance" {
                Ok(Value::Int(pct))
            } else {
                Ok(Value::Bool(g.rngs.get_mut("dice").unwrap().randint(1, 100) <= pct))
            }
        }
        "scenes" => {
            let tag = a.first().or_else(|| kw(k, "tag"));
            let mut out = vec![];
            for n in &g.scene_order {
                let ok = match tag {
                    None => true,
                    Some(Value::Str(t)) => g.scenes[n].tags.iter().any(|x| **x == **t),
                    Some(_) => false,
                };
                if ok {
                    out.push(Value::Happening("scene".into(), n.as_str().into()));
                }
            }
            Ok(list_v(out))
        }
        "roll" => {
            let ok = a.len() == 2 && int_of(&a[0]).map(|x| x >= 1).unwrap_or(false) && int_of(&a[1]).map(|x| x >= 1).unwrap_or(false);
            if !ok {
                return err("`roll(count, sides)` needs two whole numbers of at least 1", line);
            }
            let (n, s) = (int_of(&a[0]).unwrap(), int_of(&a[1]).unwrap());
            let mut total = 0;
            for _ in 0..n {
                total += g.rngs.get_mut("dice").unwrap().randint(1, s);
            }
            Ok(Value::Int(total))
        }
        "random_int" => {
            let (lo, hi) = (int_of(arg(a, 0, line, name)?), int_of(arg(a, 1, line, name)?));
            match (lo, hi) {
                (Some(l), Some(h)) => {
                    if l > h {
                        return err("`random_int(low, high)` needs low to be at most high", line);
                    }
                    Ok(Value::Int(g.rngs.get_mut("dice").unwrap().randint(l, h)))
                }
                _ => err("`random_int(low, high)` needs two whole numbers", line),
            }
        }
        "chance" => {
            let ok = a.len() == 1 && !matches!(a[0], Value::Bool(_)) && as_num(&a[0]).map(|x| (0.0..=1.0).contains(&x)).unwrap_or(false);
            if !ok {
                return err("`chance(...)` needs a percentage from 0% to 100%, for example `chance(30%)`", line);
            }
            Ok(Value::Bool(g.rngs.get_mut("dice").unwrap().random() < as_num(&a[0]).unwrap()))
        }
        "weighted_pick" => {
            let d = match arg(a, 0, line, name)? {
                Value::Dict(d) => d.clone(),
                _ => return err("`weighted_pick` needs a map of item: weight", line),
            };
            if d.borrow().len() == 0 {
                return missing("`weighted_pick` needs at least one item", line);
            }
            let keys = d.borrow().keys();
            let mut w = vec![];
            for x in &keys {
                w.push(num(d.borrow().get(x).unwrap(), line, name)?);
            }
            let i = g.rngs.get_mut("dice").unwrap().weighted(&w);
            Ok(keys[i].clone())
        }
        "length" => {
            let v = arg(a, 0, line, name)?;
            len_of(v).map(|n| Value::Int(n as i64)).ok_or_else(|| Sig::Err(LeyError::new(format!("`length` needs a list, text or map, not {}", fmt(v)), line)))
        }
        "min" => best(a, k, line, -1),
        "max" => best(a, k, line, 1),
        "clamp" => {
            let (v, lo, hi) = (arg(a, 0, line, name)?, arg(a, 1, line, name)?, arg(a, 2, line, name)?);
            // max(lo, min(hi, v)), each keeping its first argument when they tie
            let m = if cmp_or_err(v, hi, line)? == std::cmp::Ordering::Less { v } else { hi };
            Ok(if cmp_or_err(m, lo, line)? == std::cmp::Ordering::Greater { m.clone() } else { lo.clone() })
        }
        "round" => match arg(a, 0, line, name)? {
            Value::Int(i) => Ok(Value::Int(*i)),
            Value::Bool(b) => Ok(Value::Int(*b as i64)),
            Value::Float(f) | Value::Pct(f) => Ok(Value::Int(round_half_away(*f))),
            v => err(format!("`round` needs a number, not {}", fmt(v)), line),
        },
        "abs" => match arg(a, 0, line, name)? {
            Value::Int(i) => Ok(Value::Int(i.abs())),
            Value::Bool(b) => Ok(Value::Int(*b as i64)),
            Value::Float(f) | Value::Pct(f) => Ok(fl(f.abs())),
            v => err(format!("`abs` needs a number, not {}", fmt(v)), line),
        },
        "floor" | "ceil" => match arg(a, 0, line, name)? {
            Value::Int(i) => Ok(Value::Int(*i)),
            Value::Bool(b) => Ok(Value::Int(*b as i64)),
            Value::Float(f) | Value::Pct(f) => Ok(Value::Int(if name == "floor" { f.floor() as i64 } else { f.ceil() as i64 })),
            v => err(format!("`{}` needs a number, not {}", name, fmt(v)), line),
        },
        "sum" => {
            let items = items_arg(a, line, name)?;
            sum_values(&items, line)
        }
        "sqrt" => {
            let x = num(arg(a, 0, line, name)?, line, name)?;
            if x < 0.0 {
                return err("`sqrt` needs a number that is not negative", line);
            }
            Ok(fl(x.sqrt()))
        }
        "pow" => {
            let (x, y) = (arg(a, 0, line, name)?, arg(a, 1, line, name)?);
            if let (Some(b), Some(e)) = (int_of(x), int_of(y)) {
                if e >= 0 {
                    return b.checked_pow(e.min(u32::MAX as i64) as u32).map(Value::Int).ok_or_else(|| Sig::Err(LeyError::new("this number is too large for the Rust core (64-bit whole numbers)", line)));
                }
                if b == 0 {
                    return err("division by zero", line);
                }
                return Ok(fl((b as f64).powf(e as f64)));
            }
            Ok(fl(num(x, line, name)?.powf(num(y, line, name)?)))
        }
        "upper" => Ok(str_v(string(arg(a, 0, line, name)?, line, name)?.to_uppercase())),
        "lower" => Ok(str_v(string(arg(a, 0, line, name)?, line, name)?.to_lowercase())),
        "capitalize" => {
            let s = string(arg(a, 0, line, name)?, line, name)?;
            let mut c = s.chars();
            Ok(str_v(match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }))
        }
        "trim" => Ok(str_v(string(arg(a, 0, line, name)?, line, name)?.trim())),
        "replace" => {
            let (s, o, n) = (string(arg(a, 0, line, name)?, line, name)?, string(arg(a, 1, line, name)?, line, name)?, string(arg(a, 2, line, name)?, line, name)?);
            Ok(str_v(s.replace(&*o, &n)))
        }
        "starts_with" => Ok(Value::Bool(string(arg(a, 0, line, name)?, line, name)?.starts_with(&*string(arg(a, 1, line, name)?, line, name)?))),
        "ends_with" => Ok(Value::Bool(string(arg(a, 0, line, name)?, line, name)?.ends_with(&*string(arg(a, 1, line, name)?, line, name)?))),
        "split" => {
            let s = string(arg(a, 0, line, name)?, line, name)?;
            let parts: Vec<Value> = match a.get(1) {
                None | Some(Value::None) => s.split_whitespace().map(str_v).collect(),
                Some(sep) => {
                    let sep = string(sep, line, name)?;
                    if sep.is_empty() {
                        return err("`split` needs a separator that is not empty", line);
                    }
                    s.split(&*sep).map(str_v).collect()
                }
            };
            Ok(list_v(parts))
        }
        "join" => {
            let items = iterate(arg(a, 0, line, name)?).map_err(|_| Sig::Err(LeyError::new("`join` needs a list", line)))?;
            let sep = match a.get(1) { Some(s) => string(s, line, name)?, None => "".into() };
            let mut parts = vec![];
            for x in &items {
                parts.push(string(x, line, "join")?.to_string());
            }
            Ok(str_v(parts.join(&sep)))
        }
        "text" => Ok(str_v(fmt(arg(a, 0, line, name)?))),
        "int" => to_number(true, a, line),
        "double" => to_number(false, a, line),
        "related" => {
            let (rel, thing) = (arg(a, 0, line, name)?, arg(a, 1, line, name)?);
            let r = match rel {
                Value::Relation(r) => r.clone(),
                _ => return err("`related(...)` needs a relation as its first value", line),
            };
            let thing_obj = match thing {
                Value::Obj(o) => o.clone(),
                _ => return err("`related(...)` needs a person or thing as its second value", line),
            };
            let is_a = g.is_a(&thing_obj, &r.a);
            let mut others = if is_a { g.instances_of(&r.b) } else { g.instances_of(&r.a) };
            if r.symmetric {
                others = g.instances_of(&r.a);
                for o in g.instances_of(&r.b) {
                    if let Value::Obj(ob) = &o {
                        if !g.is_a(ob, &r.a) {
                            others.push(o.clone());
                        }
                    }
                }
            }
            let mut out = Dict::new();
            for o in others {
                if let Value::Obj(ob) = &o {
                    if Rc::ptr_eq(ob, &thing_obj) {
                        continue;
                    }
                    let key = if is_a || r.symmetric { r.key(thing, &o) } else { r.key(&o, thing) };
                    let v = r.data.borrow().get(&key).cloned().unwrap_or_else(|| r.default.clone());
                    out.insert(o.clone(), v);
                }
            }
            Ok(Value::Dict(rf(out)))
        }
        "assert" => {
            if !truthy(arg(a, 0, line, name)?) {
                let m = if a.len() > 1 { fmt(&a[1]) } else { "condition was false".into() };
                return err(format!("assert failed: {}", m), line);
            }
            Ok(Value::None)
        }
        "type_of" => Ok(str_v(ley_type_name(arg(a, 0, line, name)?))),
        "set" => {
            let mut d = Dict::new();
            if let Some(v) = a.first() {
                for x in iterate(v).map_err(|_| Sig::Err(LeyError::new("`set` needs a list", line)))? {
                    if d.insert(x.clone(), Value::None).is_none() {
                        return err(format!("cannot put {} in a set", fmt(&x)), line);
                    }
                }
            }
            Ok(Value::Set(rf(d)))
        }
        "stack" => Ok(Value::Stack(rf(vec![]))),
        "queue" => Ok(Value::Queue(rf(vec![]))),
        "deque" => Ok(Value::Deque(rf(vec![]))),
        "pqueue" => Ok(Value::PQueue(rf(PQ::default()))),
        "counter" => Ok(Value::Counter(rf(Dict::new()))),
        "grid" => {
            let (w, h) = (int_of(arg(a, 0, line, name)?), int_of(arg(a, 1, line, name)?));
            let fill = arg(a, 2, line, name)?.clone();
            match (w, h) {
                (Some(w), Some(h)) if w >= 0 && h >= 0 => Ok(Value::Grid(rf(GridData { w, h, cells: vec![fill; (w * h) as usize] }))),
                _ => err("`grid(width, height, fill)` needs two whole numbers", line),
            }
        }
        _ => err(format!("`{}` is not a built-in function", name), line),
    }
}

fn is_int_v(v: &Value) -> bool {
    matches!(v, Value::Int(_) | Value::Bool(_))
}

// -------------------------------------------------------------- methods
fn empty_err<T>(what: &str) -> X<T> {
    missing(format!("cannot take from an empty {}; check `is_empty()` first, or use the `_or(default)` form", what), 0)
}

const METHOD_NAMES: &[(&str, &[&str])] = &[
    ("list", &["append", "clear", "count", "extend", "index_of", "insert", "pick", "pop", "remove", "reverse", "shuffle", "sort"]),
    ("set", &["add", "discard", "intersect", "is_subset", "minus", "pick", "remove", "union"]),
    ("dict", &["clear", "discard", "get", "items", "keys", "merge", "remove", "values"]),
    ("Stack", &["clear", "is_empty", "peek", "pop", "pop_or", "push"]),
    ("Queue", &["clear", "dequeue", "dequeue_or", "enqueue", "is_empty", "peek"]),
    ("Deque", &["clear", "is_empty", "peek_back", "peek_front", "pop_back", "pop_front", "push_back", "push_front"]),
    ("PQueue", &["clear", "is_empty", "peek", "pop", "pop_or", "push"]),
    ("Counter", &["add", "count", "most_common", "remove", "total"]),
    ("Grid", &["fill", "height", "in_bounds", "neighbours", "width"]),
    ("str", &["lower", "upper"]),
];

fn pq_best(p: &PQ) -> Option<usize> {
    let mut b: Option<usize> = None;
    for (i, it) in p.items.iter().enumerate() {
        match b {
            None => b = Some(i),
            Some(j) => {
                let o = py_cmp(&it.0, &p.items[j].0).ok().flatten().unwrap_or(std::cmp::Ordering::Equal);
                // highest priority first, earliest pushed first
                if o == std::cmp::Ordering::Greater || (o == std::cmp::Ordering::Equal && it.1 < p.items[j].1) {
                    b = Some(i);
                }
            }
        }
    }
    b
}

pub fn call_method(g: &mut Game, o: &Value, name: &str, a: &[Value], k: &Kw, line: usize) -> X<Value> {
    match call_method_inner(g, o, name, a, k, line) {
        Err(Sig::Err(mut e)) if e.line == 0 => {
            e.line = line;
            Err(Sig::Err(e))
        }
        r => r,
    }
}

fn call_method_inner(g: &mut Game, o: &Value, name: &str, a: &[Value], k: &Kw, line: usize) -> X<Value> {
    let tn = type_name(o);
    let known = METHOD_NAMES.iter().find(|(t, _)| *t == tn).map(|(_, m)| m.contains(&name)).unwrap_or(false);
    if !known {
        let kinds: Vec<String> = METHOD_NAMES.iter().find(|(t, _)| *t == tn).map(|(_, m)| m.iter().map(|s| s.to_string()).collect()).unwrap_or_default();
        return err(format!("{} has no operation `{}`; {}", tn, name, g.hint(name, &kinds)), line);
    }
    let a0 = |i: usize| arg(a, i, line, name);
    let none = Ok(Value::None);
    match (o, name) {
        (Value::List(l), "append") => { l.borrow_mut().push(a0(0)?.clone()); none }
        (Value::List(l), "insert") => {
            let i = int_of(a0(0)?).ok_or_else(|| Sig::Err(LeyError::new("`insert` needs a whole-number position", line)))?;
            let n = l.borrow().len() as i64;
            let j = if i < 0 { (i + n).max(0) } else { i.min(n) };
            l.borrow_mut().insert(j as usize, a0(1)?.clone());
            none
        }
        (Value::List(l), "extend") => {
            let items = iterate(a0(0)?).map_err(|_| Sig::Err(LeyError::new("`extend` needs a list", line)))?;
            l.borrow_mut().extend(items);
            none
        }
        (Value::List(l), "pop") => {
            let n = l.borrow().len() as i64;
            if n == 0 {
                return missing("cannot take an item from an empty list", line);
            }
            let i = match a.first() { Some(v) => int_of(v).unwrap_or(-1), None => -1 };
            if !(-n <= i && i < n) {
                return missing(format!("position {} is outside this list (it has {} items)", i, n), line);
            }
            let j = if i < 0 { i + n } else { i };
            Ok(l.borrow_mut().remove(j as usize))
        }
        (Value::List(l), "remove") => {
            let v = a0(0)?;
            let pos = l.borrow().iter().position(|x| py_eq(x, v));
            match pos {
                Some(p) => { l.borrow_mut().remove(p); none }
                None => missing(format!("{} is not in this list, so it cannot be removed", fmt(v)), line),
            }
        }
        (Value::List(l), "clear") => { l.borrow_mut().clear(); none }
        (Value::List(l), "count") => { let v = a0(0)?; Ok(Value::Int(l.borrow().iter().filter(|x| py_eq(x, v)).count() as i64)) }
        (Value::List(l), "index_of") => {
            let v = a0(0)?;
            let pos = l.borrow().iter().position(|x| py_eq(x, v));
            match pos { Some(p) => Ok(Value::Int(p as i64)), None => missing(format!("{} is not in this list", fmt(v)), line) }
        }
        (Value::List(l), "sort") => {
            let mut items = l.borrow().clone();
            let rev = match kw(k, "reverse") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return err("`reverse=` is `true` or `false`", line),
            };
            match kw(k, "by") {
                None => stable_sort(&mut items, rev, line)?,
                Some(Value::Str(name)) => {
                    let mut keyed: Vec<(Value, Value)> = vec![];
                    for x in items.iter() {
                        let key = match x {
                            Value::Obj(o) => o.get(name),
                            Value::Dict(d) => d.borrow().get(&Value::Str(name.clone())).cloned(),
                            _ => None,
                        };
                        match key {
                            Some(v) => keyed.push((v, x.clone())),
                            None => return err(format!("`sort(by=\"{}\")` needs every item to have a field called `{}`, but {} does not", name, name, fmt(x)), line),
                        }
                    }
                    let mut failure = None;
                    keyed.sort_by(|a, b| {
                        let o = match py_cmp(&a.0, &b.0) {
                            Ok(Some(o)) => o,
                            Ok(None) => std::cmp::Ordering::Equal,
                            Err(()) => {
                                failure = Some(LeyError::new("cannot sort these items: they cannot be compared with each other", line));
                                std::cmp::Ordering::Equal
                            }
                        };
                        if rev { o.reverse() } else { o }
                    });
                    if let Some(e) = failure { return Err(Sig::Err(e)); }
                    items = keyed.into_iter().map(|(_, x)| x).collect();
                }
                Some(_) => return err("`by=` takes the name of a field as text, for example `xs.sort(by=\"strength\")`", line),
            }
            *l.borrow_mut() = items;
            none
        }
        (Value::List(l), "reverse") => { l.borrow_mut().reverse(); none }
        (Value::List(l), "shuffle") => {
            let mut items = l.borrow().clone();
            g.rngs.get_mut("dice").unwrap().shuffle(&mut items);
            *l.borrow_mut() = items;
            none
        }
        (Value::List(_) | Value::Set(_), "pick") => {
            let items = iterate(o).ok().unwrap();
            if items.is_empty() {
                return missing("cannot pick from an empty collection", line);
            }
            let i = g.rngs.get_mut("dice").unwrap().below(items.len() as u64) as usize;
            Ok(items[i].clone())
        }
        (Value::Set(s), "add") => {
            let v = a0(0)?;
            if s.borrow_mut().insert(v.clone(), Value::None).is_none() {
                return err(format!("cannot put {} in a set", fmt(v)), line);
            }
            none
        }
        (Value::Set(s), "remove") => {
            let v = a0(0)?;
            if s.borrow_mut().remove(v).is_none() && !s.borrow().contains(v) {
                return missing(format!("{} is not in this set", fmt(v)), 0).map_err(|e| match e { Sig::Err(mut x) => { x.line = line; Sig::Err(x) } o => o });
            }
            none
        }
        (Value::Set(s), "discard") => { s.borrow_mut().remove(a0(0)?); none }
        (Value::Set(s), "union" | "intersect" | "minus" | "is_subset") => {
            let other = iterate(a0(0)?).map_err(|_| Sig::Err(LeyError::new(format!("`{}` needs a set or list", name), line)))?;
            let mut od = Dict::new();
            for x in &other {
                od.insert(x.clone(), Value::None);
            }
            let mine = s.borrow().keys();
            match name {
                "is_subset" => Ok(Value::Bool(mine.iter().all(|x| od.contains(x)))),
                _ => {
                    let mut d = Dict::new();
                    match name {
                        "union" => {
                            for x in mine.iter().chain(other.iter()) {
                                d.insert(x.clone(), Value::None);
                            }
                        }
                        "intersect" => {
                            for x in &mine {
                                if od.contains(x) { d.insert(x.clone(), Value::None); }
                            }
                        }
                        _ => {
                            for x in &mine {
                                if !od.contains(x) { d.insert(x.clone(), Value::None); }
                            }
                        }
                    }
                    Ok(Value::Set(rf(d)))
                }
            }
        }
        (Value::Dict(d), "get") => {
            let key = a0(0)?;
            if let Some(v) = d.borrow().get(key) {
                return Ok(v.clone());
            }
            if a.len() > 1 {
                return Ok(a[1].clone());
            }
            missing(format!("there is no key {} in this map; give a fallback with `.get(key, default)` or use `key ?? default`", fmt(key)), line)
        }
        (Value::Dict(d), "keys") => Ok(list_v(d.borrow().keys())),
        (Value::Dict(d), "values") => Ok(list_v(d.borrow().iter().map(|(_, v)| v.clone()).collect())),
        (Value::Dict(d), "items") => Ok(list_v(d.borrow().iter().map(|(k, v)| tuple_v(vec![k.clone(), v.clone()])).collect())),
        (Value::Dict(d), "remove") => {
            let key = a0(0)?;
            match d.borrow_mut().remove(key) {
                Some(v) => Ok(v),
                None => missing(format!("there is no key {} in this map", fmt(key)), line),
            }
        }
        (Value::Dict(d), "discard") => { d.borrow_mut().remove(a0(0)?); none }
        (Value::Dict(d), "merge") => {
            match a0(0)? {
                Value::Dict(o) => {
                    let pairs: Vec<(Value, Value)> = o.borrow().iter().cloned().collect();
                    for (k2, v) in pairs {
                        d.borrow_mut().insert(k2, v);
                    }
                    none
                }
                _ => err("`merge` needs a map", line),
            }
        }
        (Value::Dict(d), "clear") => { d.borrow_mut().clear(); none }
        (Value::Stack(s), "push") => { s.borrow_mut().push(a0(0)?.clone()); none }
        (Value::Stack(s), "pop") => if s.borrow().is_empty() { empty_err("stack") } else { Ok(s.borrow_mut().pop().unwrap()) },
        (Value::Stack(s), "pop_or") => Ok(s.borrow_mut().pop().unwrap_or_else(|| a[0].clone())),
        (Value::Stack(s), "peek") => match s.borrow().last() { Some(v) => Ok(v.clone()), None => empty_err("stack") },
        (Value::Queue(s), "enqueue") => { s.borrow_mut().push(a0(0)?.clone()); none }
        (Value::Queue(s), "dequeue") => if s.borrow().is_empty() { empty_err("queue") } else { Ok(s.borrow_mut().remove(0)) },
        (Value::Queue(s), "dequeue_or") => if s.borrow().is_empty() { Ok(a0(0)?.clone()) } else { Ok(s.borrow_mut().remove(0)) },
        (Value::Queue(s), "peek") => match s.borrow().first() { Some(v) => Ok(v.clone()), None => empty_err("queue") },
        (Value::Deque(s), "push_front") => { s.borrow_mut().insert(0, a0(0)?.clone()); none }
        (Value::Deque(s), "push_back") => { s.borrow_mut().push(a0(0)?.clone()); none }
        (Value::Deque(s), "pop_front") => if s.borrow().is_empty() { empty_err("deque") } else { Ok(s.borrow_mut().remove(0)) },
        (Value::Deque(s), "pop_back") => if s.borrow().is_empty() { empty_err("deque") } else { Ok(s.borrow_mut().pop().unwrap()) },
        (Value::Deque(s), "peek_front") => match s.borrow().first() { Some(v) => Ok(v.clone()), None => empty_err("deque") },
        (Value::Deque(s), "peek_back") => match s.borrow().last() { Some(v) => Ok(v.clone()), None => empty_err("deque") },
        (Value::Stack(s) | Value::Queue(s) | Value::Deque(s), "is_empty") => Ok(Value::Bool(s.borrow().is_empty())),
        (Value::Stack(s) | Value::Queue(s) | Value::Deque(s), "clear") => { s.borrow_mut().clear(); none }
        (Value::PQueue(p), "push") => {
            let (v, pr) = (a0(0)?.clone(), a0(1)?.clone());
            let mut p = p.borrow_mut();
            p.n += 1;
            let n = p.n;
            p.items.push((pr, n, v));
            none
        }
        (Value::PQueue(p), "pop" | "pop_or") => {
            let b = pq_best(&p.borrow());
            match b {
                Some(i) => Ok(p.borrow_mut().items.remove(i).2),
                None => if name == "pop_or" { Ok(a0(0)?.clone()) } else { empty_err("pqueue") },
            }
        }
        (Value::PQueue(p), "peek") => match pq_best(&p.borrow()) { Some(i) => Ok(p.borrow().items[i].2.clone()), None => empty_err("pqueue") },
        (Value::PQueue(p), "is_empty") => Ok(Value::Bool(p.borrow().items.is_empty())),
        (Value::PQueue(p), "clear") => { p.borrow_mut().items.clear(); none }
        (Value::Counter(c), "add" | "remove") => {
            let key = a0(0)?.clone();
            let by = match a.get(1) { Some(v) => int_of(v).unwrap_or(1), None => 1 };
            let cur = match c.borrow().get(&key) { Some(Value::Int(i)) => *i, _ => 0 };
            let nv = if name == "add" { cur + by } else { (cur - by).max(0) };
            if c.borrow_mut().insert(key.clone(), Value::Int(nv)).is_none() {
                return err(format!("cannot count {}", fmt(&key)), line);
            }
            none
        }
        (Value::Counter(c), "count") => Ok(match c.borrow().get(a0(0)?) { Some(v) => v.clone(), None => Value::Int(0) }),
        (Value::Counter(c), "total") => Ok(Value::Int(c.borrow().iter().map(|(_, v)| int_of(v).unwrap_or(0)).sum())),
        (Value::Counter(c), "most_common") => {
            let n = int_of(a0(0)?).unwrap_or(0).max(0) as usize;
            let mut items: Vec<(usize, Value, i64)> = c.borrow().iter().enumerate().map(|(i, (k2, v))| (i, k2.clone(), int_of(v).unwrap_or(0))).collect();
            items.sort_by(|x, y| y.2.cmp(&x.2).then(x.0.cmp(&y.0)));
            Ok(list_v(items.into_iter().take(n).map(|(_, k2, v)| tuple_v(vec![k2, Value::Int(v)])).collect()))
        }
        (Value::Grid(gr), "width") => Ok(Value::Int(gr.borrow().w)),
        (Value::Grid(gr), "height") => Ok(Value::Int(gr.borrow().h)),
        (Value::Grid(gr), "in_bounds") => {
            let (x, y) = (int_of(a0(0)?).unwrap_or(-1), int_of(a0(1)?).unwrap_or(-1));
            let gr = gr.borrow();
            Ok(Value::Bool(0 <= x && x < gr.w && 0 <= y && y < gr.h))
        }
        (Value::Grid(gr), "neighbours") => {
            let (x, y) = (int_of(a0(0)?).unwrap_or(0), int_of(a0(1)?).unwrap_or(0));
            let diag = kw(k, "diagonals").map(truthy).unwrap_or(false);
            let gr = gr.borrow();
            let mut out = vec![];
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    if (dx != 0 || dy != 0) && (diag || !(dx != 0 && dy != 0)) {
                        let (nx, ny) = (x + dx, y + dy);
                        if 0 <= nx && nx < gr.w && 0 <= ny && ny < gr.h {
                            out.push(tuple_v(vec![Value::Int(nx), Value::Int(ny)]));
                        }
                    }
                }
            }
            Ok(list_v(out))
        }
        (Value::Grid(gr), "fill") => {
            let v = a0(0)?.clone();
            for c in gr.borrow_mut().cells.iter_mut() {
                *c = v.clone();
            }
            none
        }
        (Value::Str(s), "upper") => Ok(str_v(s.to_uppercase())),
        (Value::Str(s), "lower") => Ok(str_v(s.to_lowercase())),
        _ => err(format!("{} has no operation `{}`", tn, name), line),
    }
}
