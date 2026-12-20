"""Syntax tree for the Ley reference interpreter.

Plain data classes. Every node that can fail at run time carries a `line`.
"""
from dataclasses import dataclass, field
from typing import Any, List, Optional, Tuple


# ---- text -----------------------------------------------------------------
@dataclass
class Lit:
    s: str


@dataclass
class Interp:            # {expr}
    expr: Any


@dataclass
class CondText:          # {if a: x|else if b: y|z}
    branches: List[Tuple[Any, list]]      # (condition, parts)
    otherwise: Optional[list]


@dataclass
class Variants:          # {a|b|c}, {cycle: a|b}, {stick: a|b}
    mode: str            # "random" | "cycle" | "stick"
    alts: List[list]
    site: int


@dataclass
class Text:
    parts: list
    line: int


# ---- expressions ----------------------------------------------------------
@dataclass
class Num:
    v: Any


@dataclass
class Bool:
    v: bool


@dataclass
class Pct:                # 25%
    v: Any


@dataclass
class PctOf:             # 25% of expr
    v: Any
    x: Any
    line: int


@dataclass
class Name:
    id: str
    line: int


@dataclass
class Attr:
    obj: Any
    name: str
    line: int


@dataclass
class Index:
    obj: Any
    args: list
    line: int


@dataclass
class Slice:
    obj: Any
    lo: Any
    hi: Any
    line: int


@dataclass
class Call:
    fn: Any
    args: list           # [(name or None, expr)]
    line: int


@dataclass
class Bin:
    op: str
    l: Any
    r: Any
    line: int


@dataclass
class Unary:
    op: str              # "-" or "not"
    x: Any
    line: int


@dataclass
class BoolOp:
    op: str              # "and" | "or"
    l: Any
    r: Any


@dataclass
class Compare:
    op: str              # == != < <= > >= in "not in"
    l: Any
    r: Any
    line: int


@dataclass
class ListLit:
    items: list


@dataclass
class TupleLit:
    items: list


@dataclass
class MapLit:
    pairs: list


@dataclass
class SetLit:
    items: list


# ---- statements -----------------------------------------------------------
@dataclass
class Narrate:
    text: Text


@dataclass
class Assign:
    targets: list
    op: str
    value: Any
    line: int
    lasting: Any = None    # (count, unit)
    until: Any = None      # condition
    let: bool = False      # `let x = ...`: a new local value
    toward: Any = None     # `gains 20% toward T`: an expression, or "max" / "min" (the declared range)


@dataclass
class CallScene:
    name: str
    args: list
    line: int


@dataclass
class Fire:
    name: str
    args: list
    line: int
    after: Any = None      # (count, unit)
    at: Any = None         # (unit, expr): a day number on the game clock


@dataclass
class Return:
    value: Any
    line: int


@dataclass
class Continue:
    line: int


@dataclass
class Finish:
    text: Optional[Text]
    line: int


@dataclass
class Force:
    name: str
    args: list
    line: int


@dataclass
class Takes:
    n: int
    unit: str
    line: int


@dataclass
class If:
    cond: Any
    body: list
    orelse: list         # statements; an `else if` is a one-item list holding an If
    line: int = 0
    unless: bool = False     # written as `unless` (so the linter does not suggest it again)


@dataclass
class ForEach:
    names: list
    iter: Any
    body: list
    line: int
    where: Any = None


@dataclass
class Match:
    subject: Any
    arms: list           # [(exprs, body)]
    orelse: list
    line: int


@dataclass
class HubOption:
    text: Text
    guard: Any
    body: list
    line: int
    hint: Any = None
    needs: Any = None        # `needs COND`: shown but locked until true
    once: bool = False       # `once`: gone after it has been chosen
    greyed: bool = False     # `once greyed`: after use it stays listed, locked
    label: Any = None        # `"text" as name`: a stable id for the option
    fallback: bool = False   # `else`: runs only when no other option can be picked
    each: Any = None         # inside `for each NAMES in SOURCE [where C]`: (names, source, where); one option per item


@dataclass
class Hub:
    options: List[HubOption]
    line: int
    loop: bool = True        # `hub` shows its options again; `choice` shows them once and the story goes on
    once_each: bool = False  # `hub once each`: every option is once-only


@dataclass
class FirstTime:
    body: list
    orelse: list
    site: int


@dataclass
class ExprStmt:
    expr: Any


# ---- declarations ---------------------------------------------------------
@dataclass
class Param:
    name: str
    default: object = None


@dataclass
class EnumDecl:
    name: str
    values: list
    line: int


@dataclass
class GrammarRule:
    name: str
    alts: list           # list of Text
    line: int
    weights: Any = None  # per alternative: share in hundredths of a percent, or None (the rest is shared out)


@dataclass
class GrammarDecl:
    name: str
    rules: list          # list of GrammarRule
    line: int


@dataclass
class VarDecl:
    name: str
    type: Any
    value: Any
    line: int


@dataclass
class FieldDecl:
    name: str
    type: Any
    value: Any


@dataclass
class FnDecl:
    name: str
    params: list
    body: list
    line: int


@dataclass
class Trigger:
    kind: str                       # "every" | "on"
    count: int = 1                  # every N
    unit: str = "tick"
    event: str = ""
    event_params: list = field(default_factory=list)
    each_var: Optional[str] = None
    each_expr: Any = None
    cond: Any = None
    chance: Any = None
    cooldown: Any = None
    rule: str = ""
    body: list = field(default_factory=list)
    line: int = 0


@dataclass
class EntityDecl:
    name: str
    parent: Optional[str]
    traits: list
    fields: list
    fns: list
    triggers: list
    line: int


@dataclass
class TraitDecl:
    name: str
    fields: list
    fns: list
    triggers: list
    requires: list
    line: int


@dataclass
class InstanceDecl:
    type: str
    name: str
    values: list         # [(field, expr)]
    line: int


@dataclass
class RecordDecl:
    name: str
    fields: list
    line: int


@dataclass
class RelationDecl:
    name: str
    type: Any
    value: Any
    a: str
    b: str
    symmetric: bool
    line: int


@dataclass
class EventDecl:
    name: str
    params: list
    line: int


@dataclass
class RuleDecl:
    name: str
    triggers: list
    priority: int
    line: int
    cooldown: Any = None


@dataclass
class SceneDecl:
    name: str
    params: list
    when: Any
    priority: int
    once: bool
    takes: Optional[Tuple[int, str]]
    body: list
    line: int
    file: str = ""
    sequence: Optional[str] = None
    whenever: Any = None
    on_event: Optional[str] = None
    cooldown: Any = None      # (count, unit)
    chance: Any = None        # 0..1
    tags: list = field(default_factory=list)


@dataclass
class ImportDecl:
    path: str
    alias: Optional[str]
    line: int


@dataclass
class TypeRef:
    name: str
    args: list = field(default_factory=list)
    lo: Any = None
    hi: Any = None


@dataclass
class ModifierDecl:
    name: str
    priority: int
    clauses: list        # [(cond, each_var, each_expr, [Assign])]
    line: int


@dataclass
class After:
    count: int
    unit: str
    body: list
    line: int


@dataclass
class GainItem:          # ann gains Armed / items gains "sword"
    subject: Any
    item: Any
    sign: int
    line: int


@dataclass
class Repeat:
    count: Any
    body: list
    line: int


@dataclass
class While:
    cond: Any
    body: list
    line: int


@dataclass
class Stop:
    line: int


@dataclass
class Skip:
    line: int


@dataclass
class Todo:
    text: Any
    line: int


@dataclass
class Range:
    lo: Any
    hi: Any
    line: int


@dataclass
class Ternary:
    cond: Any
    a: Any
    b: Any


@dataclass
class Coalesce:
    l: Any
    r: Any


@dataclass
class Query:             # n in Npc where n.mood < 20 by n.mood
    var: str
    src: Any
    where: Any
    by: Any
    line: int


@dataclass
class ListComp:          # [n.name for n in Npc where n.mood < 20]
    expr: Any
    var: str
    src: Any
    where: Any
    line: int
