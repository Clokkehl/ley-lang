//! Syntax tree (port of proto/ley_proto/ast.py).
use std::rc::Rc;

pub type Block = Rc<Vec<Stmt>>;

#[derive(Debug, Clone)]
pub enum Part {
    Lit(String),
    Interp(Expr),
    Cond { branches: Vec<(Expr, Vec<Part>)>, otherwise: Option<Vec<Part>> },
    Variants { mode: VMode, alts: Vec<Vec<Part>>, site: usize },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VMode {
    Random,
    Cycle,
    Stick,
    Once,
}

#[derive(Debug, Clone)]
pub struct Text {
    pub parts: Vec<Part>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum Num {
    I(i64),
    F(f64),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Num(Num),
    Bool(bool),
    Pct(f64),
    PctOf(f64, Box<Expr>, usize),
    Text(Rc<Text>),
    Name(String, usize),
    Attr(Box<Expr>, String, usize),
    Index(Box<Expr>, Vec<Expr>, usize),
    Slice(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>, usize),
    Call(Box<Expr>, Vec<(Option<String>, Expr)>, usize),
    Bin(char, Box<Expr>, Box<Expr>, usize),
    Neg(Box<Expr>, usize),
    Not(Box<Expr>, usize),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Compare(&'static str, Box<Expr>, Box<Expr>, usize),
    List(Vec<Expr>),
    Tuple(Vec<Expr>),
    Map(Vec<(Expr, Expr)>),
    Set(Vec<Expr>),
    Range(Box<Expr>, Box<Expr>, usize),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Coalesce(Box<Expr>, Box<Expr>),
    Query(Rc<QueryNode>),
    ListComp(Rc<CompNode>),
}

#[derive(Debug)]
pub struct QueryNode {
    pub var: String,
    pub src: Expr,
    pub wher: Option<Expr>,
    pub by: Option<Expr>,
    pub line: usize,
}

#[derive(Debug)]
pub struct CompNode {
    pub expr: Expr,
    pub var: String,
    pub src: Expr,
    pub wher: Option<Expr>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Dur {
    pub count: i64,
    pub unit: String,
}

#[derive(Debug, Clone)]
pub struct AssignNode {
    pub targets: Vec<Expr>,
    pub op: String,
    pub value: Expr,
    pub line: usize,
    pub lasting: Option<Dur>,
    pub until: Option<Expr>,
    pub gain: bool,
    pub is_let: bool,
    /// `gains 20% toward T`
    pub toward: Option<Toward>,
}

#[derive(Debug, Clone)]
pub enum Toward {
    Max,
    Min,
    To(Expr),
}

#[derive(Debug, Clone)]
pub struct HubOption {
    pub text: Rc<Text>,
    pub guard: Option<Expr>,
    pub body: Block,
    pub hint: Option<Rc<Text>>,
    pub needs: Option<Expr>,
    pub once: bool,
    /// `once greyed`: after use it stays listed, locked
    pub greyed: bool,
    /// `"text" as name`: a stable id for the option
    pub label: Option<String>,
    /// `else`: runs only when no other option can be picked
    pub fallback: bool,
    /// inside `for each NAMES in SOURCE [where C]`: one option per item
    pub each: Option<Rc<HubEach>>,
}

#[derive(Debug, Clone)]
pub struct HubEach {
    pub names: Vec<String>,
    pub iter: Expr,
    pub wher: Option<Expr>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Narrate(Rc<Text>),
    Assign(Rc<AssignNode>),
    CallScene { name: String, args: Vec<(Option<String>, Expr)>, line: usize },
    Fire { name: String, args: Vec<(Option<String>, Expr)>, line: usize, after: Option<Dur>, at: Option<(String, Expr)> },
    Return(Option<Expr>),
    Continue,
    Finish(Option<Rc<Text>>),
    Force { name: String, args: Vec<(Option<String>, Expr)>, line: usize },
    Takes { n: i64, unit: String, line: usize },
    If { cond: Expr, body: Block, orelse: Block, line: usize, unless: bool },
    ForEach { names: Vec<String>, iter: Expr, body: Block, line: usize, wher: Option<Expr> },
    Match { subject: Expr, arms: Vec<(Vec<Expr>, Block)>, orelse: Block },
    Hub { options: Vec<HubOption>, line: usize, repeating: bool, once_each: bool },
    FirstTime { body: Block, orelse: Block, site: usize },
    ExprStmt(Expr),
    After { count: i64, unit: String, body: Block, line: usize },
    GainItem { subject: Expr, item: Expr, sign: i64, line: usize },
    Repeat { count: Expr, body: Block, line: usize },
    While { cond: Expr, body: Block, line: usize },
    Stop(usize),
    Skip(usize),
    Todo(Rc<Text>),
}

#[derive(Debug, Clone)]
pub struct TypeRef {
    pub name: String,
    pub lo: Option<Num>,
    pub hi: Option<Num>,
}

#[derive(Debug, Clone)]
pub struct FieldDecl {
    pub name: String,
    pub typ: Option<TypeRef>,
    pub value: Option<Expr>,
}

#[derive(Debug)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<String>,
    pub defaults: Vec<(String, Expr)>,
    pub body: Block,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TrigKind {
    Every,
    Whenever,
    On,
}

#[derive(Debug)]
pub struct Trigger {
    pub kind: TrigKind,
    pub count: i64,
    pub unit: String,
    pub event: String,
    pub event_params: Vec<String>,
    pub each_var: Option<String>,
    pub each_expr: Option<Expr>,
    pub cond: Option<Expr>,
    pub chance: Option<f64>,
    pub cooldown: Option<Dur>,
    pub rule: String,
    pub body: Block,
    pub line: usize,
}

#[derive(Debug)]
pub struct EntityDecl {
    pub name: String,
    pub parent: Option<String>,
    pub traits: Vec<String>,
    pub fields: Vec<FieldDecl>,
    pub fns: Vec<Rc<FnDecl>>,
    pub triggers: Vec<Rc<Trigger>>,
    pub line: usize,
}

#[derive(Debug)]
pub struct TraitDecl {
    pub name: String,
    pub fields: Vec<FieldDecl>,
    pub fns: Vec<Rc<FnDecl>>,
    pub triggers: Vec<Rc<Trigger>>,
    pub line: usize,
}

#[derive(Debug)]
pub struct InstanceDecl {
    pub typ: String,
    pub name: String,
    pub values: Vec<(String, Expr)>,
    pub line: usize,
}

#[derive(Debug)]
pub struct RecordDecl {
    pub name: String,
    pub fields: Vec<FieldDecl>,
    pub line: usize,
}

#[derive(Debug)]
pub struct RelationDecl {
    pub name: String,
    pub typ: TypeRef,
    pub value: Option<Expr>,
    pub a: String,
    pub b: String,
    pub symmetric: bool,
    pub line: usize,
}

#[derive(Debug)]
pub struct SceneDecl {
    pub name: String,
    pub params: Vec<String>,
    pub defaults: Vec<(String, Expr)>,
    pub when: Option<Expr>,
    pub priority: i64,
    pub once: bool,
    pub takes: Option<(i64, String)>,
    pub body: Block,
    pub line: usize,
    pub sequence: Option<String>,
    pub whenever: Option<Expr>,
    pub on_event: Option<String>,
    pub cooldown: Option<Dur>,
    pub chance: Option<f64>,
    pub tags: Vec<String>,
    pub file: String,
}

#[derive(Debug)]
pub struct ModClause {
    pub cond: Expr,
    pub var: Option<String>,
    pub it: Option<Expr>,
    pub body: Vec<Rc<AssignNode>>,
}

#[derive(Debug)]
pub struct ModifierDecl {
    pub name: String,
    pub priority: i64,
    pub clauses: Vec<ModClause>,
    pub line: usize,
}

#[derive(Debug)]
pub struct EnumDecl {
    pub name: String,
    pub values: Vec<String>,
    pub line: usize,
}

#[derive(Debug)]
pub struct GrammarRule {
    pub name: String,
    pub alts: Vec<Rc<Text>>,
    pub line: usize,
    /// Per alternative: share in hundredths of a percent, or None (the rest is shared out). Empty when no alternative has one.
    pub weights: Vec<Option<i64>>,
}

#[derive(Debug)]
pub struct GrammarDecl {
    pub name: String,
    pub rules: Vec<GrammarRule>,
    pub line: usize,
}

#[derive(Debug)]
pub struct VarDecl {
    pub name: String,
    pub typ: Option<TypeRef>,
    pub value: Expr,
    pub line: usize,
}

#[derive(Debug)]
pub struct EventDecl {
    pub name: String,
    pub params: Vec<String>,
    pub line: usize,
}

#[derive(Debug)]
pub struct RuleDecl {
    pub name: String,
    pub triggers: Vec<Rc<Trigger>>,
    pub priority: i64,
    pub line: usize,
}

#[derive(Debug)]
pub struct ImportDecl {
    pub path: String,
    pub alias: Option<String>,
    pub line: usize,
}

#[derive(Debug)]
pub enum Item {
    Import(ImportDecl),
    Enum(EnumDecl),
    Grammar(Rc<GrammarDecl>),
    Var(VarDecl),
    Entity(Rc<EntityDecl>),
    Trait(Rc<TraitDecl>),
    Instance(InstanceDecl),
    Record(RecordDecl),
    Relation(RelationDecl),
    Fn(Rc<FnDecl>),
    Event(EventDecl),
    Rule(Rc<RuleDecl>),
    Scene(Rc<SceneDecl>),
    Modifier(Rc<ModifierDecl>),
}
