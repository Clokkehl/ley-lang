//! Runtime values and the Python-compatible rules for printing, comparing and doing arithmetic with them.
//! The reference interpreter is written in Python, so these functions copy Python's behaviour exactly where a
//! program can observe it (equality of 1 and 1.0, floor modulo, the six-digit number printing, and so on).
use crate::{LeyError, R};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

pub type Rf<T> = Rc<RefCell<T>>;

pub fn rf<T>(x: T) -> Rf<T> {
    Rc::new(RefCell::new(x))
}

#[derive(Clone, Debug)]
pub enum Value {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Pct(f64),
    Str(Rc<str>),
    List(Rf<Vec<Value>>),
    Tuple(Rc<Vec<Value>>),
    Dict(Rf<Dict>),
    Set(Rf<Dict>),
    Range(i64, i64), // start, stop (exclusive), as in Python
    Obj(Rc<Obj>),
    Enum(Rc<str>, Rc<str>),
    Happening(Rc<str>, Rc<str>),
    QList(Rc<QList>),
    Relation(Rc<RelData>),
    Stack(Rf<Vec<Value>>),
    Queue(Rf<Vec<Value>>),
    Deque(Rf<Vec<Value>>),
    PQueue(Rf<PQ>),
    Counter(Rf<Dict>),
    Grid(Rf<GridData>),
    Callable(Rc<str>),
}

#[derive(Debug)]
pub struct Obj {
    pub typ: Rc<str>,
    pub ident: Option<Rc<str>>,
    pub fields: RefCell<Vec<(Rc<str>, Value)>>,
    pub extra: RefCell<Vec<String>>,
}

impl Obj {
    pub fn get(&self, name: &str) -> Option<Value> {
        self.fields.borrow().iter().find(|(k, _)| &**k == name).map(|(_, v)| v.clone())
    }
    pub fn has(&self, name: &str) -> bool {
        self.fields.borrow().iter().any(|(k, _)| &**k == name)
    }
    pub fn set(&self, name: &str, v: Value) {
        let mut f = self.fields.borrow_mut();
        if let Some(e) = f.iter_mut().find(|(k, _)| &**k == name) {
            e.1 = v;
        } else {
            f.push((name.into(), v));
        }
    }
    pub fn id(self: &Rc<Self>) -> usize {
        Rc::as_ptr(self) as usize
    }
    pub fn show(&self) -> String {
        match self.get("name") {
            Some(v) => fmt(&v),
            None => self.ident.as_ref().map(|s| s.to_string()).unwrap_or_else(|| self.typ.to_string()),
        }
    }
}

#[derive(Debug)]
pub struct QList {
    pub items: Vec<Value>,
    pub total: usize,
    pub keys: Option<Vec<Value>>,
}

#[derive(Debug)]
pub struct RelData {
    pub name: Rc<str>,
    pub a: Rc<str>,
    pub b: Rc<str>,
    pub symmetric: bool,
    pub default: Value,
    pub data: RefCell<HashMap<(usize, usize), Value>>,
}

impl RelData {
    pub fn key(&self, a: &Value, b: &Value) -> (usize, usize) {
        let (mut x, mut y) = (ident_of(a), ident_of(b));
        if self.symmetric && x > y {
            std::mem::swap(&mut x, &mut y);
        }
        (x, y)
    }
}

pub fn ident_of(v: &Value) -> usize {
    match v {
        Value::Obj(o) => o.id(),
        _ => 0,
    }
}

#[derive(Debug, Default)]
pub struct PQ {
    pub items: Vec<(Value, u64, Value)>, // priority, order, value
    pub n: u64,
}

#[derive(Debug)]
pub struct GridData {
    pub w: i64,
    pub h: i64,
    pub cells: Vec<Value>,
}

// ---------------------------------------------------------------- ordered maps
#[derive(Hash, PartialEq, Eq, Clone, Debug)]
pub enum HKey {
    None,
    Int(i64),
    Float(u64),
    Str(Rc<str>),
    Tuple(Vec<HKey>),
    Ptr(usize),
    Enum(Rc<str>),
}

pub fn hkey(v: &Value) -> Option<HKey> {
    Some(match v {
        Value::None => HKey::None,
        Value::Bool(b) => HKey::Int(*b as i64),
        Value::Int(i) => HKey::Int(*i),
        Value::Float(f) | Value::Pct(f) => {
            if *f == f.trunc() && f.abs() < 9.0e18 {
                HKey::Int(*f as i64)
            } else {
                HKey::Float(f.to_bits())
            }
        }
        Value::Str(s) => HKey::Str(s.clone()),
        Value::Tuple(t) => HKey::Tuple(t.iter().map(hkey).collect::<Option<Vec<_>>>()?),
        Value::Obj(o) => HKey::Ptr(o.id()),
        Value::Enum(_, n) => HKey::Enum(n.clone()),
        Value::Happening(k, n) => HKey::Str(format!("{}:{}", k, n).into()),
        Value::Range(a, b) => HKey::Tuple(vec![HKey::Int(*a), HKey::Int(*b)]),
        _ => return None,
    })
}

/// An insertion-ordered map. Sets use it with `Value::None` values.
#[derive(Debug, Default, Clone)]
pub struct Dict {
    entries: Vec<Option<(Value, Value)>>,
    index: HashMap<HKey, usize>,
}

impl Dict {
    pub fn new() -> Self {
        Dict::default()
    }
    pub fn len(&self) -> usize {
        self.index.len()
    }
    pub fn get(&self, k: &Value) -> Option<&Value> {
        let h = hkey(k)?;
        self.index.get(&h).and_then(|&i| self.entries[i].as_ref().map(|e| &e.1))
    }
    pub fn contains(&self, k: &Value) -> bool {
        hkey(k).map(|h| self.index.contains_key(&h)).unwrap_or(false)
    }
    pub fn insert(&mut self, k: Value, v: Value) -> Option<()> {
        let h = hkey(&k)?;
        if let Some(&i) = self.index.get(&h) {
            self.entries[i].as_mut().unwrap().1 = v;
        } else {
            self.index.insert(h, self.entries.len());
            self.entries.push(Some((k, v)));
        }
        Some(())
    }
    pub fn remove(&mut self, k: &Value) -> Option<Value> {
        let h = hkey(k)?;
        let i = self.index.remove(&h)?;
        let old = self.entries[i].take().map(|e| e.1);
        if self.entries.len() > 32 && self.index.len() * 2 < self.entries.len() {
            let live: Vec<(Value, Value)> = self.entries.drain(..).flatten().collect();
            self.index.clear();
            for (k, v) in live {
                self.index.insert(hkey(&k).unwrap(), self.entries.len());
                self.entries.push(Some((k, v)));
            }
        }
        old
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }
    pub fn iter(&self) -> impl Iterator<Item = &(Value, Value)> {
        self.entries.iter().flatten()
    }
    pub fn keys(&self) -> Vec<Value> {
        self.iter().map(|e| e.0.clone()).collect()
    }
}

// ---------------------------------------------------------------- numbers
pub fn round_half_away(x: f64) -> i64 {
    if x >= 0.0 {
        (x + 0.5).floor() as i64
    } else {
        -((-x + 0.5).floor() as i64)
    }
}

/// Up to six significant digits, never exponent form, the same on every machine (port of `fmt_float`).
pub fn fmt_float(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    // shortest round-trip digits, as Python's repr gives them
    let e = format!("{:e}", v.abs());
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let mut digits: Vec<u8> = mant.bytes().filter(|c| *c != b'.').map(|c| c - b'0').collect();
    let mut adj = exp; // position of the first digit: value = 0.d1d2.. * 10^(adj+1)
    if digits.len() > 6 {
        // round half even to six significant digits (the digits are exact, so ties are real ties)
        let rest = &digits[6..];
        let first = rest[0];
        let tail_nonzero = rest[1..].iter().any(|d| *d != 0);
        let up = first > 5 || (first == 5 && (tail_nonzero || digits[5] % 2 == 1));
        digits.truncate(6);
        if up {
            let mut i = 5i32;
            loop {
                if i < 0 {
                    digits.insert(0, 1);
                    digits.truncate(6);
                    adj += 1;
                    break;
                }
                if digits[i as usize] == 9 {
                    digits[i as usize] = 0;
                    i -= 1;
                } else {
                    digits[i as usize] += 1;
                    break;
                }
            }
        }
    }
    while digits.len() > 1 && *digits.last().unwrap() == 0 {
        digits.pop();
    }
    let mut s = String::new();
    if v < 0.0 {
        s.push('-');
    }
    let n = digits.len() as i32;
    if adj >= 0 {
        // integer part has adj+1 digits
        for i in 0..=adj {
            s.push((b'0' + if i < n { digits[i as usize] } else { 0 }) as char);
        }
        if n > adj + 1 {
            s.push('.');
            for d in &digits[(adj + 1) as usize..] {
                s.push((b'0' + d) as char);
            }
        }
    } else {
        s.push_str("0.");
        for _ in 0..(-adj - 1) {
            s.push('0');
        }
        for d in &digits {
            s.push((b'0' + d) as char);
        }
    }
    s
}

// ---------------------------------------------------------------- printing
pub fn fmt(v: &Value) -> String {
    match v {
        Value::None => "None".into(),
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) | Value::Pct(f) => fmt_float(*f),
        Value::Str(s) => s.to_string(),
        Value::List(l) => format!("[{}]", join(&l.borrow())),
        Value::QList(q) => format!("[{}]", join(&q.items)),
        Value::Tuple(t) => {
            if t.len() == 1 {
                format!("({},)", fmt(&t[0]))
            } else {
                format!("({})", join(t))
            }
        }
        Value::Set(s) => format!("{{{}}}", join(&s.borrow().keys())),
        Value::Dict(d) => format!(
            "{{{}}}",
            d.borrow().iter().map(|(k, x)| format!("{}: {}", fmt(k), fmt(x))).collect::<Vec<_>>().join(", ")
        ),
        Value::Range(a, b) => format!("{}..{}", a, b - 1),
        Value::Obj(o) => o.show(),
        Value::Enum(_, n) => n.to_string(),
        Value::Happening(_, n) => n.to_string(),
        Value::Stack(s) => format!("stack({})", join(&s.borrow().iter().rev().cloned().collect::<Vec<_>>())),
        Value::Queue(s) => format!("queue({})", join(&s.borrow())),
        Value::Deque(s) => format!("deque({})", join(&s.borrow())),
        Value::PQueue(p) => format!("pqueue({})", join(&pq_sorted(&p.borrow()))),
        Value::Counter(c) => format!(
            "counter({})",
            c.borrow().iter().map(|(k, n)| format!("{}: {}", fmt(k), fmt(n))).collect::<Vec<_>>().join(", ")
        ),
        Value::Grid(g) => {
            let g = g.borrow();
            format!("grid {}x{}", g.w, g.h)
        }
        Value::Relation(r) => format!("<relation {}>", r.name),
        Value::Callable(n) => format!("(callable, {})", n),
    }
}

fn join(items: &[Value]) -> String {
    items.iter().map(fmt).collect::<Vec<_>>().join(", ")
}

pub fn pq_sorted(p: &PQ) -> Vec<Value> {
    let mut v: Vec<&(Value, u64, Value)> = p.items.iter().collect();
    v.sort_by(|a, b| num_cmp(&b.0, &a.0).unwrap_or(Ordering::Equal).then(a.1.cmp(&b.1)));
    v.into_iter().map(|t| t.2.clone()).collect()
}

/// Python's name for a value's type (used in error messages and `type_of`).
/// The type as Ley names it (`text`, `double`, `map`...); an entity gives its kind and an enum value its enum.
pub fn ley_type_name(v: &Value) -> String {
    match v {
        Value::Obj(o) => o.typ.to_string(),
        Value::Enum(e, _) => e.to_string(),
        Value::None => "nothing".into(),
        Value::Float(_) => "double".into(),
        Value::Pct(_) => "percent".into(),
        Value::Str(_) => "text".into(),
        Value::QList(_) | Value::Callable(_) => if matches!(v, Value::QList(_)) { "list".into() } else { "tuple".into() },
        Value::Dict(_) => "map".into(),
        Value::Happening(..) => "event".into(),
        Value::Relation(_) => "relation".into(),
        Value::Stack(_) => "stack".into(),
        Value::Queue(_) => "queue".into(),
        Value::Deque(_) => "deque".into(),
        Value::PQueue(_) => "pqueue".into(),
        Value::Counter(_) => "counter".into(),
        Value::Grid(_) => "grid".into(),
        _ => type_name(v).to_string(),
    }
}

pub fn type_name(v: &Value) -> &'static str {
    match v {
        Value::None => "NoneType",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Pct(_) => "Percent",
        Value::Str(_) => "str",
        Value::List(_) => "list",
        Value::QList(_) => "QList",
        Value::Tuple(_) => "tuple",
        Value::Dict(_) => "dict",
        Value::Set(_) => "set",
        Value::Range(..) => "range",
        Value::Obj(_) => "Obj",
        Value::Enum(..) => "EnumVal",
        Value::Happening(..) => "Happening",
        Value::Relation(_) => "Relation",
        Value::Stack(_) => "Stack",
        Value::Queue(_) => "Queue",
        Value::Deque(_) => "Deque",
        Value::PQueue(_) => "PQueue",
        Value::Counter(_) => "Counter",
        Value::Grid(_) => "Grid",
        Value::Callable(_) => "tuple",
    }
}

// ---------------------------------------------------------------- truth, equality, order
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::None => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) | Value::Pct(f) => *f != 0.0,
        Value::Str(s) => !s.is_empty(),
        Value::List(l) => !l.borrow().is_empty(),
        Value::QList(q) => !q.items.is_empty(),
        Value::Tuple(t) => !t.is_empty(),
        Value::Dict(d) | Value::Set(d) | Value::Counter(d) => d.borrow().len() > 0,
        Value::Range(a, b) => b > a,
        Value::Stack(s) | Value::Queue(s) | Value::Deque(s) => !s.borrow().is_empty(),
        Value::PQueue(p) => !p.borrow().items.is_empty(),
        Value::Grid(g) => {
            let g = g.borrow();
            g.w * g.h > 0
        }
        _ => true,
    }
}

pub fn as_num(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(*b as i64 as f64),
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) | Value::Pct(f) => Some(*f),
        _ => None,
    }
}

pub fn is_int(v: &Value) -> bool {
    matches!(v, Value::Int(_))
}

fn as_int_like(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Int(i) => Some(*i),
        _ => None,
    }
}

fn num_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    if let (Some(x), Some(y)) = (as_int_like(a), as_int_like(b)) {
        return Some(x.cmp(&y));
    }
    as_num(a)?.partial_cmp(&as_num(b)?)
}

pub fn items_of(v: &Value) -> Option<Vec<Value>> {
    Some(match v {
        Value::List(l) => l.borrow().clone(),
        Value::QList(q) => q.items.clone(),
        Value::Tuple(t) => t.to_vec(),
        _ => return None,
    })
}

pub fn py_eq(a: &Value, b: &Value) -> bool {
    use Value::*;
    if let (Some(x), Some(y)) = (as_num(a), as_num(b)) {
        if let (Some(i), Some(j)) = (as_int_like(a), as_int_like(b)) {
            return i == j;
        }
        return x == y;
    }
    match (a, b) {
        (None, None) => true,
        (Str(x), Str(y)) => x == y,
        (Obj(x), Obj(y)) => Rc::ptr_eq(x, y),
        (Enum(_, x), Enum(_, y)) => x == y,
        (Range(a1, b1), Range(a2, b2)) => (a1, b1) == (a2, b2),
        (Dict(x), Dict(y)) | (Counter(x), Counter(y)) => {
            if Rc::ptr_eq(x, y) {
                return true;
            }
            let (x, y) = (x.borrow(), y.borrow());
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).map(|w| py_eq(v, w)).unwrap_or(false))
        }
        (Set(x), Set(y)) => {
            let (x, y) = (x.borrow(), y.borrow());
            x.len() == y.len() && x.iter().all(|(k, _)| y.contains(k))
        }
        (Relation(x), Relation(y)) => Rc::ptr_eq(x, y),
        (Stack(x), Stack(y)) | (Queue(x), Queue(y)) | (Deque(x), Deque(y)) => Rc::ptr_eq(x, y),
        (PQueue(x), PQueue(y)) => Rc::ptr_eq(x, y),
        (Grid(x), Grid(y)) => Rc::ptr_eq(x, y),
        _ => match (items_of(a), items_of(b)) {
            (Some(x), Some(y)) if matches!((a, b), (Tuple(_), Tuple(_))) || !matches!(a, Tuple(_)) && !matches!(b, Tuple(_)) => {
                x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| py_eq(p, q))
            }
            _ => false,
        },
    }
}

/// `<`, `<=` and friends. Err(()) is Python's TypeError.
pub fn py_cmp(a: &Value, b: &Value) -> Result<Option<Ordering>, ()> {
    use Value::*;
    if let (Some(_), Some(_)) = (as_num(a), as_num(b)) {
        return Ok(num_cmp(a, b));
    }
    match (a, b) {
        (Str(x), Str(y)) => Ok(Some(x.chars().cmp(y.chars()))),
        (List(_) | QList(_), List(_) | QList(_)) | (Tuple(_), Tuple(_)) => {
            let (x, y) = (items_of(a).unwrap(), items_of(b).unwrap());
            for (p, q) in x.iter().zip(y.iter()) {
                if !py_eq(p, q) {
                    return py_cmp(p, q);
                }
            }
            Ok(Some(x.len().cmp(&y.len())))
        }
        (Set(x), Set(y)) => {
            // subset order: only <= and >= are meaningful; we report Less/Greater/Equal when comparable
            let (x, y) = (x.borrow(), y.borrow());
            let xs = x.iter().all(|(k, _)| y.contains(k));
            let ys = y.iter().all(|(k, _)| x.contains(k));
            Ok(match (xs, ys) {
                (true, true) => Some(Ordering::Equal),
                (true, false) => Some(Ordering::Less),
                (false, true) => Some(Ordering::Greater),
                _ => Option::None,
            })
        }
        _ => Err(()),
    }
}

/// `x in container`. Err(()) is Python's TypeError.
pub fn py_in(x: &Value, c: &Value) -> Result<bool, ()> {
    Ok(match c {
        Value::Str(s) => match x {
            Value::Str(t) => s.contains(&**t),
            _ => return Err(()),
        },
        Value::Dict(d) | Value::Counter(d) | Value::Set(d) => {
            if hkey(x).is_none() {
                return Err(());
            }
            d.borrow().contains(x)
        }
        Value::Range(a, b) => match as_num(x) {
            Some(n) => n == n.trunc() && (*a as f64) <= n && n < (*b as f64),
            None => false,
        },
        Value::List(_) | Value::QList(_) | Value::Tuple(_) | Value::Stack(_) | Value::Queue(_) | Value::Deque(_) | Value::PQueue(_) | Value::Grid(_) => {
            iterate(c).map_err(|_| ())?.iter().any(|y| py_eq(x, y))
        }
        _ => return Err(()),
    })
}

pub struct NotIterable;

pub fn iterate(v: &Value) -> Result<Vec<Value>, NotIterable> {
    Ok(match v {
        Value::List(l) => l.borrow().clone(),
        Value::QList(q) => q.items.clone(),
        Value::Tuple(t) => t.to_vec(),
        Value::Set(s) | Value::Dict(s) | Value::Counter(s) => s.borrow().keys(),
        Value::Range(a, b) => (*a..*b).map(Value::Int).collect(),
        Value::Str(s) => s.chars().map(|c| Value::Str(c.to_string().into())).collect(),
        Value::Stack(s) => s.borrow().iter().rev().cloned().collect(),
        Value::Queue(s) | Value::Deque(s) => s.borrow().clone(),
        Value::PQueue(p) => pq_sorted(&p.borrow()),
        Value::Grid(g) => g.borrow().cells.clone(),
        _ => return Err(NotIterable),
    })
}

pub fn len_of(v: &Value) -> Option<usize> {
    Some(match v {
        Value::Str(s) => s.chars().count(),
        Value::List(l) => l.borrow().len(),
        Value::QList(q) => q.items.len(),
        Value::Tuple(t) => t.len(),
        Value::Set(s) | Value::Dict(s) | Value::Counter(s) => s.borrow().len(),
        Value::Range(a, b) => (b - a).max(0) as usize,
        Value::Stack(s) | Value::Queue(s) | Value::Deque(s) => s.borrow().len(),
        Value::PQueue(p) => p.borrow().items.len(),
        Value::Grid(g) => {
            let g = g.borrow();
            (g.w * g.h) as usize
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------- arithmetic (Python's rules)
fn overflow(line: usize) -> LeyError {
    LeyError::new("this number is too large for the Rust core (64-bit whole numbers)", line)
}

fn pyfloor_mod(a: f64, b: f64) -> f64 {
    let m = a % b;
    if m != 0.0 && ((m < 0.0) != (b < 0.0)) {
        m + b
    } else {
        m
    }
}

pub fn binop(op: char, l: &Value, r: &Value, line: usize) -> R<Value> {
    use Value::*;
    if matches!(l, Str(_)) && op == '+' && !matches!(r, Str(_)) {
        return Err(LeyError::new(format!("cannot join text and {}; use `text({})` first", fmt(r), fmt(r)), line));
    }
    if matches!(r, Str(_)) && op == '+' && !matches!(l, Str(_)) {
        return Err(LeyError::new(format!("cannot join {} and text; use `text(...)` first", fmt(l)), line));
    }
    let bad = || LeyError::new(format!("cannot use `{}` on {} and {}", op, fmt(l), fmt(r)), line);
    if let (Some(a), Some(b)) = (as_int_like(l), as_int_like(r)) {
        return match op {
            '+' => a.checked_add(b).map(Int).ok_or_else(|| overflow(line)),
            '-' => a.checked_sub(b).map(Int).ok_or_else(|| overflow(line)),
            '*' => a.checked_mul(b).map(Int).ok_or_else(|| overflow(line)),
            '/' => {
                if b == 0 {
                    Err(LeyError::new("division by zero", line))
                } else {
                    Ok(Float(a as f64 / b as f64))
                }
            }
            '%' => {
                if b == 0 {
                    Err(LeyError::new("division by zero", line))
                } else {
                    Ok(Int(a.rem_euclid(b) + if b < 0 && a.rem_euclid(b) != 0 { b } else { 0 }))
                }
            }
            _ => Err(bad()),
        };
    }
    if let (Some(a), Some(b)) = (as_num(l), as_num(r)) {
        return match op {
            '+' => Ok(Float(a + b)),
            '-' => Ok(Float(a - b)),
            '*' => Ok(Float(a * b)),
            '/' => {
                if b == 0.0 {
                    Err(LeyError::new("division by zero", line))
                } else {
                    Ok(Float(a / b))
                }
            }
            '%' => {
                if b == 0.0 {
                    Err(LeyError::new("division by zero", line))
                } else {
                    Ok(Float(pyfloor_mod(a, b)))
                }
            }
            _ => Err(bad()),
        };
    }
    match (op, l, r) {
        ('+', Str(a), Str(b)) => Ok(Str(format!("{}{}", a, b).into())),
        ('+', List(_) | QList(_), List(_) | QList(_)) => {
            let mut v = items_of(l).unwrap();
            v.extend(items_of(r).unwrap());
            Ok(List(rf(v)))
        }
        ('+', Tuple(a), Tuple(b)) => {
            let mut v = a.to_vec();
            v.extend(b.iter().cloned());
            Ok(Tuple(Rc::new(v)))
        }
        ('*', Str(s), n) | ('*', n, Str(s)) if as_int_like(n).is_some() => Ok(Str(s.repeat(as_int_like(n).unwrap().max(0) as usize).into())),
        ('*', List(_), n) | ('*', n, List(_)) if as_int_like(n).is_some() => {
            let src = if matches!(l, List(_)) { l } else { r };
            let items = items_of(src).unwrap();
            let k = as_int_like(n).unwrap().max(0) as usize;
            let mut v = Vec::new();
            for _ in 0..k {
                v.extend(items.iter().cloned());
            }
            Ok(List(rf(v)))
        }
        ('-', Set(a), Set(b)) => {
            let (a, b) = (a.borrow(), b.borrow());
            let mut d = crate::value::Dict::new();
            for (k, _) in a.iter() {
                if !b.contains(k) {
                    d.insert(k.clone(), Value::None);
                }
            }
            Ok(Set(rf(d)))
        }
        _ => Err(bad()),
    }
}

pub fn neg(v: &Value, line: usize) -> R<Value> {
    match v {
        Value::Bool(b) => Ok(Value::Int(-(*b as i64))),
        Value::Int(i) => i.checked_neg().map(Value::Int).ok_or_else(|| overflow(line)),
        Value::Float(f) | Value::Pct(f) => Ok(Value::Float(-f)),
        _ => Err(LeyError::new(format!("cannot use `-` on {}", fmt(v)), line)),
    }
}

pub fn str_v(s: impl Into<Rc<str>>) -> Value {
    Value::Str(s.into())
}

pub fn list_v(v: Vec<Value>) -> Value {
    Value::List(rf(v))
}

pub fn tuple_v(v: Vec<Value>) -> Value {
    Value::Tuple(Rc::new(v))
}
