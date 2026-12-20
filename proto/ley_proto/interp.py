"""Runtime for the Ley reference interpreter: world, rules, director, scenes."""
import difflib
import math
import glob
import os
import tomllib
from collections import defaultdict

from . import ast as A
from .rng import LeyRandom, TWO_PI, ln as rng_ln, exp as rng_exp, cos as rng_cos
from .parser import LeyError, MissingError, parse_source


# ------------------------------------------------------------ signals
class ReturnSignal(Exception):
    def __init__(self, value=None):
        self.value = value


class ContinueSignal(Exception):
    pass


# Typed answers are only ever text. They are never run, never read as a template, and never trusted: control characters
# (terminal escape codes, backspaces), invisible direction-changing characters and over-long lines are removed.
_INVISIBLE = set(range(0x200B, 0x2010)) | set(range(0x202A, 0x202F)) | set(range(0x2060, 0x2065)) | set(range(0x2066, 0x206A)) | {0xFEFF}


def clean_answer(text, limit):
    import unicodedata
    kept = "".join(ch for ch in text if unicodedata.category(ch) != "Cc" and ord(ch) not in _INVISIBLE)
    return kept.strip()[:limit]


class ReloadSignal(BaseException):
    """The player typed `back`, `back NAME` or `load NAME`: stop this run so the tool can replay up to a chosen point."""
    def __init__(self, choices, picks, answers, migrate=False):
        self.choices, self.picks, self.answers, self.migrate = choices, picks, answers, migrate


class FinishSignal(Exception):
    pass


class StopSignal(Exception):
    def __init__(self, line=0):
        self.line = line


class SkipSignal(StopSignal):
    pass


# ------------------------------------------------------------ values
class EnumVal:
    def __init__(self, enum, name):
        self.enum, self.name = enum, name

    def __repr__(self):
        return self.name.rsplit(".", 1)[-1]      # a library enum value prints without its import name


def option_label(text):
    """A hub option's text as written, with each `{...}` shown as {...}; used in reports."""
    return "".join(p.s if isinstance(p, A.Lit) else "{...}" for p in text.parts)


class Obj:
    """An entity instance or record value."""

    def __init__(self, typ, ident, fields):
        self.type, self.ident, self.fields = typ, ident, fields
        self.extra = []            # traits gained while playing

    def __repr__(self):
        return str(self.fields.get("name", self.ident or self.type))


PRONOUN_ATTRS = {"they", "them", "their", "theirs", "themself", "are", "were", "have", "does", "s"}
PRONOUN_SETS = {
    "she/her": (("she", "her", "her", "hers", "herself"), False),
    "he/him": (("he", "him", "his", "his", "himself"), False),
    "they/them": (("they", "them", "their", "theirs", "themself"), True),
    "it/its": (("it", "it", "its", "its", "itself"), False),
}


def parse_pronouns(raw, line):
    key = raw.strip().lower()
    if key in PRONOUN_SETS:
        return PRONOUN_SETS[key]
    parts = key.split("/")
    if len(parts) == 5:
        return tuple(parts), False
    if len(parts) == 6 and parts[5] == "plural":            # xe/xem/xyr/xyrs/xemself/plural: takes "are", "have" like "they"
        return tuple(parts[:5]), True
    close = difflib.get_close_matches(key, list(PRONOUN_SETS), n=1)
    tip = f" Did you mean `{close[0]}`?" if close else ""
    raise LeyError(f"I don't know the pronouns \"{raw}\".{tip} Use \"she/her\", \"he/him\", \"they/them\", \"it/its\", "
                   f"or all five forms like \"xe/xem/xyr/xyrs/xemself\"", line)


class Happening:
    """Anything that can happen: a scene, an event or a rule. Has .times, .last and .since."""

    def __init__(self, kind, name):
        self.kind, self.name = kind, name

    def __repr__(self):
        return self.name


class QList(list):
    """The result of a query like `n in Npc where n.mood < 20`."""
    total = 0
    keys = None


class Relation:
    def __init__(self, decl, default):
        self.decl, self.default, self.data = decl, default, {}

    def key(self, a, b):
        if self.decl.symmetric and id(a) > id(b):
            a, b = b, a
        return (id(a), id(b))

    def get(self, a, b):
        return self.data.get(self.key(a, b), self.default)

    def set(self, a, b, v):
        self.data[self.key(a, b)] = v


class Stack:
    def __init__(self):
        self.items = []

    def __len__(self):
        return len(self.items)

    def __iter__(self):
        return iter(reversed(self.items))


class Queue(Stack):
    def __iter__(self):
        return iter(self.items)


class Deque(Queue):
    pass


class PQueue:
    def __init__(self):
        self.items, self.n = [], 0

    def __len__(self):
        return len(self.items)

    def __iter__(self):
        return iter(v for _, _, v in sorted(self.items, key=lambda t: (-t[0], t[1])))


class Counter:
    def __init__(self):
        self.d = {}

    def __len__(self):
        return len(self.d)

    def __iter__(self):
        return iter(self.d)


class Grid:
    def __init__(self, w, h, fill):
        self.w, self.h, self.cells = w, h, [[fill] * w for _ in range(h)]

    def _chk(self, k):
        x, y = k
        if not (0 <= x < self.w and 0 <= y < self.h):
            raise IndexError(f"({x}, {y}) is outside this {self.w} by {self.h} grid")
        return x, y

    def __getitem__(self, k):
        x, y = self._chk(k)
        return self.cells[y][x]

    def __setitem__(self, k, v):
        x, y = self._chk(k)
        self.cells[y][x] = v

    def __iter__(self):
        return iter(c for row in self.cells for c in row)

    def __len__(self):
        return self.w * self.h


class Percent(float):
    """A percentage such as 25% (stored as 0.25). Kept as its own kind of value so that `x -= p` means the same
    whether you write `x -= 10%` or keep the percentage in a variable first."""


class OSet:
    """A set that remembers insertion order, so printing and looping are the same on every machine."""

    def __init__(self, items=()):
        self.d = {}
        for x in items:
            self.d[x] = None

    def add(self, x):
        self.d[x] = None

    def discard(self, x):
        self.d.pop(x, None)

    def remove(self, x):
        if x not in self.d:
            raise MissingError(f"{fmt(x)} is not in this set", 0)
        del self.d[x]

    def __contains__(self, x):
        return x in self.d

    def __iter__(self):
        return iter(list(self.d))

    def __len__(self):
        return len(self.d)

    def __or__(self, o):
        return OSet(list(self.d) + [x for x in o if x not in self.d])

    def __and__(self, o):
        return OSet(x for x in self.d if x in o)

    def __sub__(self, o):
        return OSet(x for x in self.d if x not in o)

    def __le__(self, o):
        return all(x in o for x in self.d)

    def __eq__(self, o):
        return isinstance(o, OSet) and self.d.keys() == o.d.keys()

    __hash__ = None


OSet.__name__ = "set"


def round_half_away(x):
    """The one rounding rule: halves go away from zero (2.5 -> 3, -2.5 -> -3)."""
    return int(math.floor(x + 0.5)) if x >= 0 else -int(math.floor(-x + 0.5))


def fmt_float(v):
    """Up to six significant digits, never exponent form, the same on every machine."""
    from decimal import Decimal, ROUND_HALF_EVEN
    if v != v:
        return "nan"
    if v in (float("inf"), float("-inf")):
        return "inf" if v > 0 else "-inf"
    if v == int(v) and abs(v) < 1e15:
        return str(int(v))
    d = Decimal(repr(v))
    d = d.quantize(Decimal(1).scaleb(d.adjusted() - 5), rounding=ROUND_HALF_EVEN)
    text = format(d, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return text


def fmt(v):
    if isinstance(v, (Stack, Queue, Deque, PQueue)):
        return type(v).__name__.lower() + "(" + ", ".join(fmt(x) for x in v) + ")"
    if isinstance(v, Counter):
        return "counter(" + ", ".join(f"{fmt(k)}: {n}" for k, n in v.d.items()) + ")"
    if isinstance(v, Grid):
        return "grid " + str(v.w) + "x" + str(v.h)
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        return fmt_float(v)
    if isinstance(v, (EnumVal,)):
        return v.name
    if isinstance(v, Obj):
        return str(v.fields.get("name", v.ident or v.type))
    if isinstance(v, list):
        return "[" + ", ".join(fmt(x) for x in v) + "]"
    if isinstance(v, tuple):
        return "(" + ", ".join(fmt(x) for x in v) + ")"
    if isinstance(v, OSet):
        return "{" + ", ".join(fmt(x) for x in v) + "}"
    if isinstance(v, range):
        return f"{v.start}..{v.stop - 1}"
    if isinstance(v, dict):
        return "{" + ", ".join(f"{fmt(k)}: {fmt(x)}" for k, x in v.items()) + "}"
    return str(v)


class Config:
    def __init__(self, d=None):
        d = d or {}
        self.seed = d.get("project", {}).get("seed", 1)
        t = d.get("time", {})
        self.tick_name = t.get("tick", "tick")
        self.units = dict(t.get("units", {}))
        self.start = int(t.get("start", 1))
        self.check_model = d.get("checks", {}).get("model", "linear")
        lim = d.get("limits", {})
        # Safety limits. Every one ends in a clear error (or a "runaway" stop), never a hang. Raise them in ley.toml
        # under [limits] when a game really needs more; there is no built-in ceiling on what a program can compute.
        self.loop_rounds = int(lim.get("loop_rounds", 100000))
        self.answer_chars = int(lim.get("answer_chars", 200))
        self.hub_rounds = int(lim.get("hub_rounds", 500))
        self.settle_rounds = int(lim.get("settle_rounds", 100))
        self.call_depth = int(lim.get("call_depth", 200))
        self.scenes = int(lim.get("scenes", 2000))
        self.output_chars = int(lim.get("output_chars", 5_000_000))
        self.allow_back = bool(d.get("project", {}).get("allow_back", True))
        self.renamed = {str(k): str(v) for k, v in d.get("renamed", {}).items()}   # old option text -> new option text
        self.percent_mode = str(d.get("project", {}).get("percent_mode", "plain"))
        if self.percent_mode not in ("plain", "fairmath"):
            raise LeyError(f"`percent_mode` must be \"plain\" or \"fairmath\", not \"{self.percent_mode}\" (under [project] in ley.toml)", 0)
        self.allow_force = bool(d.get("project", {}).get("allow_force", d.get("allow_force", False)))
        self.achievements = {}          # name -> description
        self.ach_meta = {}              # name -> (title, points, hidden)
        ach_items = list(d.get("achievements", {}).items())
        ach_items = [kv for kv in ach_items if not isinstance(kv[1], dict)] + sorted(kv for kv in ach_items if isinstance(kv[1], dict))
        for k, v in ach_items:
            if isinstance(v, dict):
                self.achievements[str(k)] = str(v.get("description", ""))
                self.ach_meta[str(k)] = (str(v.get("title", k)), int(v.get("points", 0)), bool(v.get("hidden", False)))
            else:
                self.achievements[str(k)] = str(v)
        proj = d.get("project", {})
        self.title = str(proj.get("title", ""))
        self.author = str(proj.get("author", ""))
        self.game_id = str(proj.get("id", ""))


def load_project(path):
    """Return (config, items) for a project directory or a single .ley file."""
    if os.path.isdir(path):
        libdir = os.path.join(path, "libs") + os.sep
        genroot = os.path.abspath(os.path.join(path, "generated")) + os.sep
        files = sorted(f for f in glob.glob(os.path.join(path, "**", "*.ley"), recursive=True)
                       if not os.path.abspath(f).startswith(os.path.abspath(libdir)) and not os.path.abspath(f).startswith(genroot))
        cfg_path = os.path.join(path, "ley.toml")
    else:
        files = [path]
        cfg_path = os.path.join(os.path.dirname(path) or ".", "ley.toml")
    cfg = {}
    if os.path.exists(cfg_path):
        with open(cfg_path, "rb") as f:
            cfg = tomllib.load(f)
    items = []
    root_dir = path if os.path.isdir(path) else os.path.dirname(path) or "."
    from .setup import generate, merge_config
    gen_src, gen_cfg, _ = generate(root_dir) if os.path.isdir(path) else (None, {}, None)
    if gen_cfg:
        cfg = merge_config(cfg, gen_cfg)
    if gen_src:
        try:
            parsed = parse_source(gen_src, "setup")
        except LeyError as e:
            raise LeyError(f"the rules built from setup/ do not read as Ley: {e.args[0].split(': ', 1)[-1]} "
                           "(run `ley build-rules PROJECT` and look at generated/rules.ley, line " + str(e.line) + ")", 0) from None
        for it in parsed:
            if isinstance(it, list):
                items.extend(it)
            else:
                items.append(it)
    for fp in files:
        with open(fp, encoding="utf-8") as f:
            try:
                parsed = parse_source(f.read(), fp)
            except LeyError as e:
                raise LeyError(f"{os.path.relpath(fp)}: {e}".split(": ", 1)[-1], e.line) from None
        for it in parsed:
            for one in (it if isinstance(it, list) else [it]):
                try:
                    one._src = os.path.relpath(fp, path if os.path.isdir(path) else os.path.dirname(path) or ".")
                except (AttributeError, TypeError):
                    pass
                items.append(one)
    root = path if os.path.isdir(path) else os.path.dirname(path) or "."
    if any(type(i).__name__ == "ImportDecl" for i in items):
        from .modules import resolve_imports
        items = resolve_imports(items, root, parse_source)
    return Config(cfg), items


class Frame:
    def __init__(self, locals_=None, self_obj=None):
        self.locals = locals_ or {}
        self.self_obj = self_obj
        self.lets = {}             # name -> the `let` statement that made it (running the same `let` again is fine)


class Game:
    def __init__(self, config, items, chooser=None, echo=None):
        self.cfg = config
        self.chooser = chooser
        self.echo = echo
        self.out = []
        self.warnings = {}
        self.rngs = {n: LeyRandom(f"{config.seed}:{n}") for n in ("director", "text", "dice", "player", "world")}
        self.times = defaultdict(int)       # (kind, name) -> how many times it happened
        self.last = {}                      # (kind, name) -> tick it last happened
        self.cd = {}                        # cooldown bookkeeping for rules
        self.sched = []                     # things scheduled with `after` / `at`
        self.site_rngs = {}
        self.depth = 0
        self.out_chars = 0
        self.choice_log = []
        self.used_options = set()      # `once` hub options already chosen
        self.unlocked = []             # achievements unlocked so far, in order
        self.answer_queue = []         # typed answers to give first (a loaded save, or --answer), for `ask`
        self.answers_log = []          # every answer given so far; saved next to the choices
        self.live_ask = False          # a person is typing: `ask` reads a line
        self.hub_log = None            # set by `ley test --every-option`: which hub options were declared, offered, chosen
        self.in_stats = False
        self.pick_log = []             # the text of each option picked, so a save survives edits to the game
        self.answer_marks = []         # how many typed answers had been given before each choice
        self.checkpoints = []          # (name, choices so far, answers so far)
        self.restart = False           # `restart_game()` was called
        self.picked_label = ""         # label of the option last picked (`picked()`)
        self.picked_n = 0              # its number in the menu (`picked_number()`)
        self.locked = []               # (text, reason) of the options shown locked at the current hub
        self.sched_seq = 0
        self.temp = []                      # temporary effects (`lasting`, `until`)
        self.rule_names = set()
        self.tick_no = 0
        self.globals = {}
        self.enums = {}
        self.enum_vals = {}
        self.types = {}          # entity/record name -> info dict
        self.traits = {}
        self.instances = {}
        self.inst_order = []
        self.relations = {}
        self.events = {}
        self.fns = {}
        self.scenes = {}
        self.scene_order = []
        self.rules = []
        self.queue = []
        self.played = set()
        self.visits = defaultdict(int)
        self.first_seen = set()
        self.sites = {}
        self.forced = None
        self.finished = False
        self.ending = None
        self.stop = None
        self.cost = 0
        self.scene_count = 0
        self.cur_scene = None
        self.modifiers = []
        self.eff = {}
        self.eff_dirty = True
        self.raw = 0
        self.prev = {}
        self.pending = []
        self.settling = False
        self.seq = {}
        self.grammars = {}            # name -> {rule name: GrammarRule}
        self.gram_last = {}           # (grammar, rule) -> index of the alternative used last time
        self.gram_table = {}          # (grammar, rule) -> shares of 10000 per alternative, for rules that have weights
        self._build(items)

    # ------------------------------------------------------------ build
    def _build(self, items):
        by = defaultdict(list)
        for it in items:
            by[type(it).__name__].append(it)
        self.check_names(items)
        for gd in by["GrammarDecl"]:
            self.grammars[gd.name] = {r.name: r for r in gd.rules}
            for r in gd.rules:
                self.gram_table[(gd.name, r.name)] = self._weight_table(gd.name, r)
            if "start" not in self.grammars[gd.name]:
                raise LeyError(f"grammar `{gd.name}` needs a rule called `start`, which is what `{{{gd.name}}}` writes", gd.line)
        for e in by["EnumDecl"]:
            self.enums[e.name] = e
            for v in e.values:
                self.enum_vals[v] = EnumVal(e.name, v)
        for r in by["RecordDecl"]:
            self.types[r.name] = {"kind": "record", "decl": r, "fields": {f.name: f for f in r.fields},
                                  "parent": None, "triggers": [], "ranges": self._ranges(r.fields)}
        for t in by["TraitDecl"]:
            self.traits[t.name] = t
        for en in by["EntityDecl"]:
            self.types[en.name] = {"kind": "entity", "decl": en, "parent": en.parent}
        for name in list(self.types):
            if self.types[name]["kind"] == "entity":
                self._flatten(name)
        for rel in by["RelationDecl"]:
            self.relations[rel.name] = Relation(rel, self.eval(rel.value, Frame()) if rel.value else 0)
            self._ranges_rel = getattr(self, "_ranges_rel", {})
            if rel.type.lo is not None:
                self._ranges_rel[rel.name] = (rel.type.lo, rel.type.hi)
        for ev in by["EventDecl"]:
            self.events[ev.name] = ev
        for fn in by["FnDecl"]:
            self.fns[fn.name] = fn
        for inst in by["InstanceDecl"]:
            self._make_instance(inst)
        self.gtypes = {}
        self.granges = {}
        for v in by["VarDecl"]:
            kind = v.type.name if v.type is not None and v.type.name in ("int", "double") else None
            if kind:
                self.gtypes[v.name] = kind
                if v.type.lo is not None:
                    self.granges[v.name] = (v.type.lo, v.type.hi)
            self.globals[v.name] = self.coerce_num(kind, self.eval(v.value, Frame()), v.name, v.line)
        for r in by["RuleDecl"]:
            self.rule_names.add(r.name)
            for tr in r.triggers:
                self.rules.append((r.priority, len(self.rules), tr, None, r.name))
        for m in by["ModifierDecl"]:
            self.modifiers.append(m)
        self.modifiers.sort(key=lambda m: -m.priority)
        for s in by["SceneDecl"]:
            if s.name in self.scenes:
                raise LeyError(f"scene `{s.name}` is defined twice", s.line)
            self.scenes[s.name] = s
            self.scene_order.append(s.name)
            if s.sequence:
                self.seq.setdefault(s.sequence, []).append(s.name)

    @staticmethod
    def _ranges(fields):
        return {f.name: (f.type.lo, f.type.hi) for f in fields
                if f.type is not None and f.type.lo is not None}

    def _flatten(self, name):
        info = self.types[name]
        if "fields" in info:
            return info
        d = info["decl"]
        fields, triggers, ranges, fns = {}, [], {}, {}
        if d.parent:
            if d.parent not in self.types:
                raise LeyError(f"`{name}` is a kind of `{d.parent}`, which does not exist", d.line)
            p = self._flatten(d.parent)
            fields.update(p["fields"])
            triggers += p["triggers"]
            ranges.update(p["ranges"])
            fns.update(p["fns"])
        for tn in d.traits:
            if tn not in self.traits:
                raise LeyError(f"`{name}` has trait `{tn}`, which does not exist", d.line)
            t = self.traits[tn]
            for f in t.fields:
                fields[f.name] = f
            ranges.update(self._ranges(t.fields))
            triggers += t.triggers
            fns.update({f.name: f for f in t.fns})
        for f in d.fields:
            fields[f.name] = f
        ranges.update(self._ranges(d.fields))
        triggers += d.triggers
        fns.update({f.name: f for f in d.fns})
        info.update(fields=fields, triggers=triggers, ranges=ranges, fns=fns)
        return info

    def _make_instance(self, inst):
        if inst.type not in self.types:
            raise LeyError(f"unknown kind `{inst.type}`; {self._hint(inst.type, self.types)}", inst.line)
        info = self.types[inst.type]
        obj = Obj(inst.type, inst.name, {})
        fr = Frame(self_obj=obj)
        for fname, f in info["fields"].items():
            obj.fields[fname] = self.eval(f.value, fr) if f.value is not None else None
        for fname, expr in inst.values:
            if fname not in info["fields"]:
                raise LeyError(f"`{inst.type}` has no field `{fname}`; {self._hint(fname, info['fields'])}", inst.line)
            obj.fields[fname] = self.eval(expr, Frame())
        if "knows" not in obj.fields:
            obj.fields["knows"] = OSet()       # every entity can know things: `ann.knows gains "secret"`
        self.instances[inst.name] = obj
        self.inst_order.append(obj)
        return obj

    # ---------------------------------------------------------- helpers
    def _hint(self, name, pool):
        m = difflib.get_close_matches(name, list(pool), n=3, cutoff=0.6)
        return "did you mean " + " or ".join(f"`{x}`" for x in m) + "?" if m else "check the spelling"

    def warn(self, code, msg):
        self.warnings.setdefault((code, msg), 0)
        self.warnings[(code, msg)] += 1

    def say(self, line):
        self.out_chars += len(line) + 1
        if self.out_chars > self.cfg.output_chars:
            raise LeyError(f"the game has printed more than {self.cfg.output_chars} characters; is something repeating? "
                           f"(raise `output_chars` under [limits] in ley.toml if this is intended)", 0)
        self.out.append(line)
        if self.echo:
            self.echo(line)

    def is_a(self, obj, typename):
        t = obj.type
        while t:
            if t == typename:
                return True
            t = self.types[t].get("parent")
        return False

    def instances_of(self, typename):
        return [o for o in self.inst_order if self.is_a(o, typename)]

    def unit_ticks(self, unit):
        u = unit[:-1] if unit.endswith("s") and unit[:-1] in self._known_units() else unit
        if u in ("tick", self.cfg.tick_name):
            return 1
        if u in self.cfg.units:
            return self.cfg.units[u]
        raise LeyError(f"unknown time unit `{unit}`; {self._hint(unit, list(self.cfg.units) + [self.cfg.tick_name])} "
                       f"(units come from [time] in ley.toml, which is looked for in the project folder)", 0)

    def _known_units(self):
        return set(self.cfg.units) | {"tick", self.cfg.tick_name}

    # --------------------------------------------------------- names
    def lookup(self, name, fr, line):
        if name in fr.locals:
            return fr.locals[name]
        if fr.self_obj is not None and name in fr.self_obj.fields:
            return self.modded((id(fr.self_obj), name), fr.self_obj.fields[name])
        if name in self.globals:
            return self.modded((0, name), self.globals[name])
        if name in self.enum_vals:
            return self.enum_vals[name]
        if name == self.cfg.tick_name:
            return self.tick_no + self.cfg.start     # the game clock, named after the tick: `day`, `turn`, ...
        if name in self.instances:
            return self.instances[name]
        if name in self.grammars:
            return self.expand(name, "start", fr, line, 0)
        if name in self.relations:
            return self.relations[name]
        if name in self.types and self.types[name]["kind"] == "entity":
            return self.instances_of(name)
        for kind, pool_ in (("scene", self.scenes), ("event", self.events), ("rule", self.rule_names)):
            if name in pool_:
                return Happening(kind, name)
        if name in self.types or name in self.fns or name in BUILTINS:
            return ("callable", name)
        pool = (list(fr.locals) + list(self.globals) + list(self.enum_vals) + list(self.instances)
                + list(BUILTINS))
        raise LeyError(f"I don't know the name `{name}`; {self._hint(name, pool)}", line)

    @staticmethod
    def _pct_text(bp):
        s = str(bp // 100)
        return s if bp % 100 == 0 else s + "." + f"{bp % 100:02d}".rstrip("0")

    def _weight_table(self, gname, r):
        """Shares (out of 10000) for each alternative of a rule with weights, or None for a plain rule."""
        if r.weights is None:
            return None
        given = sum(w for w in r.weights if w is not None)
        free = [i for i, w in enumerate(r.weights) if w is None]
        if given > 10000:
            raise LeyError(f"the weights in rule `{r.name}` of grammar `{gname}` add up to {self._pct_text(given)}%, which is more than 100%", r.line)
        if not free and given != 10000:
            raise LeyError(f"the weights in rule `{r.name}` of grammar `{gname}` add up to {self._pct_text(given)}%. "
                           f"They must add up to 100%, or leave some alternatives without a weight to share the rest", r.line)
        table = [w if w is not None else 0 for w in r.weights]
        if free:
            rest = 10000 - given
            for n, i in enumerate(free):
                table[i] = rest // len(free) + (1 if n < rest % len(free) else 0)
        return table

    def expand(self, gname, rule, fr, line, depth):
        """Write one piece of text from a grammar: pick an alternative of `rule` (never the one used last time, when there is a
        choice) and fill in any rule it mentions."""
        if depth > 30:
            raise LeyError(f"grammar `{gname}` goes too deep at rule `{rule}`: does a rule use itself with no way out?", line)
        rules = self.grammars[gname]
        alts = rules[rule].alts
        last = self.gram_last.get((gname, rule))
        table = self.gram_table[(gname, rule)]
        if table is not None:                 # weighted: follow the odds exactly, repeats allowed
            roll = self.rngs["text"].randrange(10000)
            k = 0
            while roll >= table[k]:
                roll -= table[k]
                k += 1
        elif len(alts) > 1 and last is not None:
            k = self.rngs["text"].randrange(len(alts) - 1)
            if k >= last:
                k += 1
        else:
            k = self.rngs["text"].randrange(len(alts))
        self.gram_last[(gname, rule)] = k
        alt = alts[k]
        found = set()
        for p in alt.parts:
            self._rule_names_in(p, rules, found)
        loc = dict(fr.locals)
        for n in rules:                    # the rules it mentions are written in the order they are defined
            if n in found:
                loc[n] = self.expand(gname, n, fr, line, depth + 1)
        return self.render(alt, Frame(loc, fr.self_obj))

    def _rule_names_in(self, part, rules, found):
        from .analysis import exprs_in

        def note(expr):
            for n in exprs_in(expr):
                if isinstance(n, A.Name) and n.id in rules:
                    found.add(n.id)
        if isinstance(part, A.Interp):
            note(part.expr)
        elif isinstance(part, A.CondText):
            for cond, ps in part.branches:
                note(cond)
                for q in ps:
                    self._rule_names_in(q, rules, found)
            for q in part.otherwise or []:
                self._rule_names_in(q, rules, found)
        elif isinstance(part, A.Variants):
            for alt in part.alts:
                for q in alt:
                    self._rule_names_in(q, rules, found)

    def assign_name(self, name, value, fr, line):
        if name in fr.locals:
            fr.locals[name] = value
        elif fr.self_obj is not None and name in fr.self_obj.fields:
            self.set_field(fr.self_obj, name, value, line)
        elif name in self.globals:
            self.globals[name] = self.coerce_num(self.gtypes.get(name), value, name, line)
            rng = self.granges.get(name)
            if rng and isinstance(value, (int, float)) and not isinstance(value, bool) and not (rng[0] <= value <= rng[1]):
                self.warn("T010", f"{name} went out of its range {rng[0]}..{rng[1]} (value {fmt(value)})")
        elif name == self.cfg.tick_name:
            raise LeyError(f"`{name}` is the game clock and moves by itself; use `takes` to make time pass", line)
        else:
            pool = list(fr.locals) + list(self.globals)
            raise LeyError(f"`{name}` has not been created yet, so it cannot be changed here; {self._hint(name, pool)} "
                           f"If it is a new value, create it at the top of a file first, for example `{name} = 0`", line)

    def check_names(self, items):
        """One name, one meaning. A name cannot be a builtin, the game clock, or declared twice, even as a different kind of thing."""
        kinds = {"SceneDecl": "scene", "EventDecl": "event", "RuleDecl": "rule", "EntityDecl": "kind", "TraitDecl": "trait",
                 "RecordDecl": "record", "EnumDecl": "enum", "FnDecl": "function", "VarDecl": "variable",
                 "InstanceDecl": "character or thing", "RelationDecl": "relation", "GrammarDecl": "grammar"}
        seen = {}
        reserved_names = {self.cfg.tick_name: "the game clock", "tick": "the game clock"}
        for b in BUILTINS:
            reserved_names.setdefault(b, "a built-in function")

        def claim(name, kind, line):
            if name in reserved_names:
                raise LeyError(f"`{name}` is already {reserved_names[name]}, so it cannot also be a {kind}. Pick another name, for example `my_{name}` or `{name}_total`", line)
            if name in seen:
                prev_kind, prev_line = seen[name]
                raise LeyError(f"`{name}` is already a {prev_kind} (line {prev_line}), so it cannot also be a {kind}. Pick another name", line)
            seen[name] = (kind, line)
        for it in items:
            k = kinds.get(type(it).__name__)
            if k is None:
                continue
            claim(it.name, k, getattr(it, "line", 0))
            if k == "enum":
                for v in it.values:
                    claim(v, "value of enum " + it.name, getattr(it, "line", 0))
        for it in items:                      # a grammar's rule names are read as plain names inside its texts, so they must be free
            if type(it).__name__ == "GrammarDecl":
                for r in it.rules:
                    if r.name in seen:
                        raise LeyError(f"`{r.name}` is a rule of grammar `{it.name}` and also a {seen[r.name][0]} (line {seen[r.name][1]}). Pick another name for one of them", r.line)

    def check_loop_name(self, name, fr, line):
        if name in self.globals or name in self.instances or name in self.enum_vals or name == self.cfg.tick_name \
                or name in BUILTINS or name in self.scenes or name in self.events or name in self.rule_names \
                or name in self.types or name in self.fns:
            raise LeyError(f"`{name}` is already used for something else, so a loop cannot use it as its own name. Pick another name", line)

    @staticmethod
    def coerce_num(kind, value, name, line):
        """A whole number (`int`) never quietly holds 3.5, and a `double` always holds a double."""
        if isinstance(value, bool) or kind is None:
            return value
        if kind == "int" and isinstance(value, float):
            if value == int(value):
                return int(value)
            raise LeyError(f"`{name}` is a whole number (int) and cannot hold {fmt(value)}. "
                           f"Use `round(...)`, `floor(...)` or `ceil(...)`, or declare it as `double`", line)
        if kind == "double" and isinstance(value, int):
            return float(value)
        return value

    def set_field(self, obj, name, value, line):
        if name not in obj.fields:
            raise LeyError(f"`{obj}` has no field `{name}`; {self._hint(name, obj.fields)}", line)
        decl = self.types[obj.type].get("fields", {}).get(name)
        if decl is not None and decl.type is not None and decl.type.name in ("int", "double"):
            value = self.coerce_num(decl.type.name, value, name, line)
        rng = self.types[obj.type]["ranges"].get(name)
        if rng and isinstance(value, (int, float)) and not (rng[0] <= value <= rng[1]):
            self.warn("T010", f"{obj.type}.{name} went out of its range {rng[0]}..{rng[1]} (value {fmt(value)})")
        obj.fields[name] = value

    # ---------------------------------------------------------- eval
    def eval(self, n, fr):
        m = getattr(self, "e_" + type(n).__name__)
        return m(n, fr)

    def e_Num(self, n, fr):
        return n.v

    def e_Bool(self, n, fr):
        return n.v

    def e_Text(self, n, fr):
        return self.render(n, fr)

    def e_Range(self, n, fr):
        lo, hi = self.eval(n.lo, fr), self.eval(n.hi, fr)
        if not (isinstance(lo, int) and isinstance(hi, int)):
            raise LeyError("a range like `1..5` needs whole numbers at both ends", n.line)
        return range(lo, hi + 1)

    def e_Ternary(self, n, fr):
        return self.eval(n.a, fr) if self.eval(n.cond, fr) else self.eval(n.b, fr)

    def e_Coalesce(self, n, fr):
        try:
            return self.eval(n.l, fr)
        except MissingError:
            return self.eval(n.r, fr)

    def source_items(self, v):
        if isinstance(v, dict):
            return list(v.items())
        if isinstance(v, OSet):
            return list(v)
        return list(v)

    def e_Query(self, n, fr):
        self.check_loop_name(n.var, fr, n.line)
        items = self.source_items(self.eval(n.src, fr))
        out = QList()
        out.total = len(items)
        out.keys = [] if n.by is not None else None
        for it in items:
            f2 = Frame(dict(fr.locals), fr.self_obj)
            f2.locals[n.var] = it
            if n.where is None or self.eval(n.where, f2):
                out.append(it)
                if n.by is not None:
                    out.keys.append(self.eval(n.by, f2))
        return out

    def e_ListComp(self, n, fr):
        self.check_loop_name(n.var, fr, n.line)
        out = []
        for it in self.source_items(self.eval(n.src, fr)):
            f2 = Frame(dict(fr.locals), fr.self_obj)
            f2.locals[n.var] = it
            if n.where is None or self.eval(n.where, f2):
                out.append(self.eval(n.expr, f2))
        return out

    def e_Pct(self, n, fr):
        return Percent(n.v / 100)

    def e_PctOf(self, n, fr):
        return self.eval(n.x, fr) * n.v / 100

    def e_Name(self, n, fr):
        return self.lookup(n.id, fr, n.line)

    def e_Attr(self, n, fr):
        o = self.eval(n.obj, fr)
        if isinstance(o, Happening):
            return self.happening_attr(o, n.name, n.line)
        if isinstance(o, Obj):
            if n.name in o.fields:
                return self.modded((id(o), n.name), o.fields[n.name])
            if n.name.lower() in PRONOUN_ATTRS:
                return self.pronoun(o, n.name, n.line)
            raise LeyError(f"`{o}` has no field `{n.name}`; {self._hint(n.name, o.fields)}", n.line)
        raise LeyError(f"cannot read `.{n.name}` from {type(o).__name__}", n.line)

    def happening_attr(self, h, name, line):
        key = (h.kind, h.name)
        if name == "times":
            return self.times[key]
        if name == "last":
            return self.last[key] + self.cfg.start if key in self.last else 0
        if name == "since":
            return self.tick_no - self.last[key] if key in self.last else self.tick_no
        if name == "tags" and h.kind == "scene":
            return list(self.scenes[h.name].tags)
        if name == "name":
            return h.name
        raise LeyError(f"`{h.name}` has no `.{name}`; try .times, .last or .since", line)

    def pronoun(self, obj, attr, line):
        raw = obj.fields.get("pronouns")
        if raw is None:
            raise LeyError(f"`{obj}` has no `pronouns` field, so `.{attr}` does not work. Add `pronouns: text = \"she/her\"` "
                           f"to the kind (or `\"he/him\"`, `\"they/them\"`, `\"it/its\"`)", line)
        forms, plural = parse_pronouns(raw, line)
        key = attr.lower()
        table = {"they": forms[0], "them": forms[1], "their": forms[2], "theirs": forms[3], "themself": forms[4],
                 "are": "are" if plural else "is", "were": "were" if plural else "was",
                 "have": "have" if plural else "has", "does": "do" if plural else "does",
                 "s": "" if plural else "s"}
        out = table[key]
        return out[:1].upper() + out[1:] if attr[:1].isupper() else out

    # ---- continuous modifiers: effective value = base value with active modifiers on top
    def modded(self, key, base):
        if not (self.modifiers or self.temp) or self.raw:
            return base
        if self.eff_dirty:
            self.recompute_effects()
        ops = self.eff.get(key)
        if not ops or not isinstance(base, (int, float)) or isinstance(base, bool):
            return base
        v = base
        for op, val, pct in ops:
            if op == "=":
                v = val
            elif op == "+=":
                v = v * (1 + val) if pct else v + val
            elif op == "-=":
                v = v * (1 - val) if pct else v - val
            elif op == "*=":
                v = v * val
            elif op == "/=":
                v = v / val if val else v
        if isinstance(base, int) and isinstance(v, float):
            v = round_half_away(v)
        return v

    def recompute_effects(self):
        self.eff_dirty = False
        self.eff = {}
        self.raw += 1
        try:
            for m in self.modifiers:
                for cond, var, it, body in m.clauses:
                    items = list(self.eval(it, Frame())) if var else [None]
                    for item in items:
                        fr = Frame({var: item} if var else {})
                        if not self.eval(cond, fr):
                            continue
                        for st in body:
                            t = st.targets[0]
                            if isinstance(t, A.Name) and t.id in self.globals:
                                key = (0, t.id)
                            elif isinstance(t, A.Attr):
                                o = self.eval(t.obj, fr)
                                if not isinstance(o, Obj) or t.name not in o.fields:
                                    raise LeyError(f"modifier `{m.name}`: cannot change `.{t.name}` here", st.line)
                                key = (id(o), t.name)
                            else:
                                raise LeyError(f"modifier `{m.name}` can only change a variable or a field", st.line)
                            val = self.eval(st.value, fr)
                            self.eff.setdefault(key, []).append((st.op, val, isinstance(val, Percent)))
            keep = []
            for t in self.temp:
                if t["exp"] is not None and self.tick_no >= t["exp"]:
                    continue
                if t["done"]:
                    continue
                keep.append(t)
                self.eff.setdefault(t["key"], []).append((t["op"], t["val"], t["pct"]))
            self.temp = keep
        finally:
            self.raw -= 1

    def e_Index(self, n, fr):
        o = self.eval(n.obj, fr)
        args = [self.eval(a, fr) for a in n.args]
        if isinstance(o, Relation):
            if len(args) != 2:
                raise LeyError("a relation is read with two things, like `trust[a, b]`", n.line)
            return o.get(args[0], args[1])
        k = args[0] if len(args) == 1 else tuple(args)
        try:
            return o[k]
        except KeyError:
            raise MissingError(f"there is no key {fmt(k)} in this map; keys are {fmt(list(o))}", n.line) from None
        except IndexError:
            raise MissingError(f"position {fmt(k)} is outside this list (it has {len(o)} items)", n.line) from None
        except TypeError:
            raise LeyError(f"cannot look up {fmt(k)} here", n.line) from None

    def e_Slice(self, n, fr):
        o = self.eval(n.obj, fr)
        lo = self.eval(n.lo, fr) if n.lo else None
        hi = self.eval(n.hi, fr) if n.hi else None
        return o[lo:hi]

    def e_ListLit(self, n, fr):
        return [self.eval(x, fr) for x in n.items]

    def e_TupleLit(self, n, fr):
        return tuple(self.eval(x, fr) for x in n.items)

    def e_MapLit(self, n, fr):
        return {self.eval(k, fr): self.eval(v, fr) for k, v in n.pairs}

    def e_SetLit(self, n, fr):
        return OSet(self.eval(x, fr) for x in n.items)

    def e_Unary(self, n, fr):
        v = self.eval(n.x, fr)
        return (not v) if n.op == "not" else -v

    def e_BoolOp(self, n, fr):
        l = self.eval(n.l, fr)
        if n.op == "and":
            return self.eval(n.r, fr) if l else l
        return l if l else self.eval(n.r, fr)

    def e_Compare(self, n, fr):
        l, r = self.eval(n.l, fr), self.eval(n.r, fr)
        op = n.op
        try:
            if op == "==":
                return l == r
            if op == "!=":
                return l != r
            if op == "<":
                return l < r
            if op == "<=":
                return l <= r
            if op == ">":
                return l > r
            if op == ">=":
                return l >= r
            if op == "in":
                return l in r
            return l not in r
        except TypeError:
            raise LeyError(f"cannot compare {fmt(l)} with {fmt(r)}", n.line) from None

    def e_Bin(self, n, fr):
        l, r = self.eval(n.l, fr), self.eval(n.r, fr)
        return self.binop(n.op, l, r, n.line)

    def binop(self, op, l, r, line):
        if isinstance(l, str) and op == "+" and not isinstance(r, str):
            raise LeyError(f"cannot join text and {fmt(r)}; use `text({fmt(r)})` first", line)
        if isinstance(r, str) and op == "+" and not isinstance(l, str):
            raise LeyError(f"cannot join {fmt(l)} and text; use `text(...)` first", line)
        try:
            if op == "+":
                return l + r
            if op == "-":
                return l - r
            if op == "*":
                return l * r
            if op == "/":
                return l / r
            if op == "%":
                return l % r
        except ZeroDivisionError:
            raise LeyError("division by zero", line) from None
        except TypeError:
            raise LeyError(f"cannot use `{op}` on {fmt(l)} and {fmt(r)}", line) from None
        raise LeyError(f"unknown operator {op}", line)

    def e_Call(self, n, fr):
        args = [(nm, self.eval(a, fr)) for nm, a in n.args]
        pos = [v for nm, v in args if nm is None]
        named = {nm: v for nm, v in args if nm is not None}
        f = n.fn
        if isinstance(f, A.Attr):
            o = self.eval(f.obj, fr)
            if isinstance(o, Obj):
                fn = self.types[o.type].get("fns", {}).get(f.name)
                if fn is None:
                    for tn in o.extra:
                        fn = next((x for x in self.traits[tn].fns if x.name == f.name), None)
                        if fn:
                            break
                if fn:
                    return self.call_fn(fn, pos, named, Frame(self_obj=o), n.line)
                raise LeyError(f"`{o}` has no function `{f.name}`", n.line)
            return self.method(o, f.name, pos, named, n.line)
        if isinstance(f, A.Name):
            if f.id in fr.locals or (fr.self_obj and f.id in fr.self_obj.fields) or f.id in self.globals:
                raise LeyError(f"`{f.id}` is a value, not a function", n.line)
            if f.id in self.fns:
                return self.call_fn(self.fns[f.id], pos, named, Frame(), n.line)
            if f.id in self.types and self.types[f.id]["kind"] == "record":
                return self.make_record(f.id, pos, named, n.line)
            if f.id in BUILTINS:
                return BUILTINS[f.id](self, pos, named, n.line)
            self.lookup(f.id, fr, n.line)
        raise LeyError("this cannot be called like a function", n.line)

    def make_record(self, name, pos, named, line):
        info = self.types[name]
        obj = Obj(name, None, {})
        flist = list(info["fields"].values())
        for i, f in enumerate(flist):
            if i < len(pos):
                obj.fields[f.name] = pos[i]
            elif f.name in named:
                obj.fields[f.name] = named[f.name]
            elif f.value is not None:
                obj.fields[f.name] = self.eval(f.value, Frame())
            else:
                raise LeyError(f"`{name}(...)` needs a value for `{f.name}`", line)
        return obj

    def call_fn(self, fn, pos, named, fr, line):
        names = [p.name for p in fn.params]
        if len(pos) > len(names):
            raise LeyError(f"`{fn.name}` takes {len(names)} values but was given {len(pos)}", line)
        for nm, v in zip(names, pos):
            fr.locals[nm] = v
        for nm, v in named.items():
            if nm not in names:
                raise LeyError(f"`{fn.name}` has no parameter `{nm}`; {self._hint(nm, names)}", line)
            fr.locals[nm] = v
        for p in fn.params:
            if p.name not in fr.locals:
                if p.default is None:
                    raise LeyError(f"`{fn.name}` needs a value for `{p.name}`", line)
                fr.locals[p.name] = self.eval(p.default, fr)
        self.depth += 1
        if self.depth > self.cfg.call_depth:
            self.depth = 0
            raise LeyError(f"`{fn.name}` calls itself too deeply ({self.cfg.call_depth} levels; "
                           f"a game that really needs more can raise `call_depth` under [limits] in ley.toml)", line)
        try:
            self.exec_block(fn.body, fr)
        except ReturnSignal as r:
            return r.value
        finally:
            self.depth = max(0, self.depth - 1)
        return None

    def method(self, o, name, pos, named, line):
        fn = METHODS.get((type(o).__name__, name))
        if fn is not None:
            try:
                return fn(self, o, pos, named, line)
            except LeyError as e:
                if not e.line:                  # errors raised deep inside a collection operation point at the call
                    e.line = line
                    e.args = (f"line {line}: {e.args[0].split(': ', 1)[1]}",)
                raise
        kinds = sorted(n for (t, n) in METHODS if t == type(o).__name__)
        raise LeyError(f"{type(o).__name__} has no operation `{name}`; {self._hint(name, kinds)}", line)

    # ---------------------------------------------------------- text
    def render(self, t, fr):
        return "".join(self.render_parts(t.parts, fr))

    def render_parts(self, parts, fr):
        out = []
        for p in parts:
            if isinstance(p, A.Lit):
                out.append(p.s)
            elif isinstance(p, A.Interp):
                out.append(fmt(self.eval(p.expr, fr)))
            elif isinstance(p, A.CondText):
                for cond, ps in p.branches:
                    if self.eval(cond, fr):
                        out.extend(self.render_parts(ps, fr))
                        break
                else:
                    if p.otherwise is not None:
                        out.extend(self.render_parts(p.otherwise, fr))
            elif isinstance(p, A.Variants):
                if p.mode == "random":
                    k = self.rngs["text"].randrange(len(p.alts))
                elif p.mode == "once":
                    k = 1 if p.site in self.sites else 0
                    self.sites[p.site] = k
                elif p.mode == "cycle":
                    k = self.sites.get(p.site, -1) + 1
                    k %= len(p.alts)
                    self.sites[p.site] = k
                else:
                    if p.site not in self.sites:
                        self.sites[p.site] = self.rngs["text"].randrange(len(p.alts))
                    k = self.sites[p.site]
                out.extend(self.render_parts(p.alts[k], fr))
        return out

    # ---------------------------------------------------------- exec
    def exec_block(self, stmts, fr):
        for s in stmts:
            self.eff_dirty = True
            try:
                getattr(self, "x_" + type(s).__name__)(s, fr)
            except LeyError as e:
                ln = getattr(s, "line", 0) or getattr(getattr(s, "expr", None), "line", 0) or getattr(getattr(s, "text", None), "line", 0)
                if not e.line and ln:                         # an error raised without a position points at this statement
                    e.line = ln
                    e.args = (f"line {e.line}: {e.args[0].split(': ', 1)[1]}",)
                raise

    def x_Narrate(self, s, fr):
        self.say(self.render(s.text, fr))

    def x_ExprStmt(self, s, fr):
        self.eval(s.expr, fr)

    def target_key(self, t, fr, line):
        self.raw += 1
        try:
            if isinstance(t, A.Name):
                if t.id in fr.locals:
                    raise LeyError("a temporary change needs a variable or a field, not a local name", line)
                if fr.self_obj is not None and t.id in fr.self_obj.fields:
                    return (id(fr.self_obj), t.id)
                if t.id in self.globals:
                    return (0, t.id)
                raise LeyError(f"I don't know the name `{t.id}`; {self._hint(t.id, self.globals)}", line)
            if isinstance(t, A.Attr):
                o = self.eval(t.obj, fr)
                if not isinstance(o, Obj) or t.name not in o.fields:
                    raise LeyError(f"cannot change `.{t.name}` here", line)
                return (id(o), t.name)
        finally:
            self.raw -= 1
        raise LeyError("a temporary change needs a variable or a field", line)

    def x_Assign(self, s, fr):
        if s.let:
            name = s.targets[0].id
            if name in fr.locals and fr.lets.get(name) is not s:
                raise LeyError(f"`{name}` already exists here. To change it, write `{name} = ...` without `let`", s.line)
            if name in self.globals or name in self.instances or name in self.enum_vals or name == self.cfg.tick_name \
                    or name in BUILTINS or name in self.scenes or name in self.events or name in self.rule_names \
                    or name in self.types or name in self.fns or (fr.self_obj is not None and name in fr.self_obj.fields):
                raise LeyError(f"`{name}` is already used for something else, so a `let` cannot use it as its own name. Pick another name", s.line)
            fr.locals[name] = self.eval(s.value, fr)
            fr.lets[name] = s
            return
        if getattr(s, "gain", False):
            self.raw += 1
            try:
                cur = self.eval(s.targets[0], fr)
            finally:
                self.raw -= 1
            if isinstance(cur, (list, OSet, Counter)):       # `bag gains 5` on a collection adds the item 5
                return self.x_GainItem(A.GainItem(s.targets[0], s.value, 1 if s.op == "+=" else -1, s.line), fr)
        if s.lasting or s.until is not None:
            key = self.target_key(s.targets[0], fr, s.line)
            val = self.eval(s.value, fr)
            exp = self.tick_no + s.lasting[0] * self.unit_ticks_line(s.lasting[1], s.line) if s.lasting else None
            until = (s.until, Frame(dict(fr.locals), fr.self_obj)) if s.until is not None else None
            self.temp.append({"key": key, "op": s.op, "val": val, "pct": isinstance(val, Percent), "exp": exp, "until": until, "done": False})
            return
        if len(s.targets) > 1:
            vals = self.eval(s.value, fr)
            if len(vals) != len(s.targets):
                raise LeyError(f"cannot unpack {len(vals)} values into {len(s.targets)} names", s.line)
            for t, v in zip(s.targets, vals):
                self.store(t, v, fr, s.line)
            return
        t = s.targets[0]
        v = self.eval(s.value, fr)
        if s.op != "=":
            self.raw += 1
            try:
                cur = self.eval(t, fr)
            finally:
                self.raw -= 1
            if isinstance(v, Percent) and s.op in ("+=", "-=") and (s.toward is not None or self.cfg.percent_mode == "fairmath"):
                v = cur + (self.fair_target(s, t, fr) - cur) * v
            elif isinstance(v, Percent) and s.op in ("+=", "-="):
                # `x -= 10%` means 10% of the current value; `x -= 10` is a flat amount
                v = cur * (1 + v if s.op == "+=" else 1 - v)
            else:
                v = self.binop(s.op[0], cur, v, s.line)
            if isinstance(cur, int) and not isinstance(cur, bool) and isinstance(v, float):
                v = round_half_away(v)
        self.store(t, v, fr, s.line)

    def range_of(self, t, fr):
        if isinstance(t, A.Name):
            if t.id in fr.locals:
                return None
            if fr.self_obj is not None and t.id in fr.self_obj.fields:
                return self.types[fr.self_obj.type]["ranges"].get(t.id)
            return self.granges.get(t.id)
        if isinstance(t, A.Attr):
            o = self.eval(t.obj, fr)
            return self.types[o.type]["ranges"].get(t.name) if isinstance(o, Obj) else None
        if isinstance(t, A.Index):
            o = self.eval(t.obj, fr)
            return getattr(self, "_ranges_rel", {}).get(o.decl.name) if isinstance(o, Relation) else None
        return None

    def fair_target(self, s, t, fr):
        """Where a fairmath percentage moves the value to: the declared top for `+=`, the declared bottom for `-=`,
        or what `toward` says."""
        if s.toward is not None and s.toward not in ("max", "min"):
            return self.eval(s.toward, fr)
        rng = self.range_of(t, fr)
        if rng is None:
            what = {A.Name: lambda: t.id, A.Attr: lambda: t.name}.get(type(t), lambda: "this value")()
            raise LeyError(f"a percentage change like `{s.op} 10%` moves `{what}` toward the top or bottom of its range, but `{what}` has no range. "
                           f"Declare one, for example `{what}: int[0..100] = 50`, or say where it goes: `gains 10% toward 100`", s.line)
        if s.toward == "min":
            return rng[0]
        if s.toward == "max":
            return rng[1]
        return rng[1] if s.op == "+=" else rng[0]

    def store(self, t, v, fr, line):
        if isinstance(t, A.Name):
            self.assign_name(t.id, v, fr, line)
        elif isinstance(t, A.Attr):
            o = self.eval(t.obj, fr)
            if not isinstance(o, Obj):
                raise LeyError(f"cannot set `.{t.name}` here", line)
            self.set_field(o, t.name, v, line)
        elif isinstance(t, A.Index):
            o = self.eval(t.obj, fr)
            args = [self.eval(a, fr) for a in t.args]
            if isinstance(o, Relation):
                rng = getattr(self, "_ranges_rel", {}).get(o.decl.name)
                if rng and isinstance(v, (int, float)) and not (rng[0] <= v <= rng[1]):
                    self.warn("T010", f"relation {o.decl.name} went out of its range {rng[0]}..{rng[1]} (value {fmt(v)})")
                o.set(args[0], args[1], v)
            else:
                o[args[0] if len(args) == 1 else tuple(args)] = v
        else:
            raise LeyError("cannot assign to this", line)

    def x_If(self, s, fr):
        self.exec_block(s.body if self.eval(s.cond, fr) else s.orelse, fr)

    def x_ForEach(self, s, fr):
        for nm in s.names:
            self.check_loop_name(nm, fr, s.line)
        it = self.source_items(self.eval(s.iter, fr))
        for item in it:
            if len(s.names) == 1:
                fr.locals[s.names[0]] = item
            else:
                if len(item) != len(s.names):
                    raise LeyError(f"cannot unpack {len(item)} values into {len(s.names)} names", s.line)
                for nm, v in zip(s.names, item):
                    fr.locals[nm] = v
            if s.where is not None and not self.eval(s.where, fr):
                continue
            try:
                self.exec_block(s.body, fr)
            except SkipSignal:
                continue
            except StopSignal:
                break

    def x_Repeat(self, s, fr):
        n = self.eval(s.count, fr)
        if not isinstance(n, int):
            raise LeyError("`repeat` needs a whole number of times", s.line)
        for _ in range(n):
            try:
                self.exec_block(s.body, fr)
            except SkipSignal:
                continue
            except StopSignal:
                break

    def x_While(self, s, fr):
        for _ in range(self.cfg.loop_rounds):
            if not self.eval(s.cond, fr):
                return
            try:
                self.exec_block(s.body, fr)
            except SkipSignal:
                continue
            except StopSignal:
                return
        raise LeyError(f"this `while` has run {self.cfg.loop_rounds} times; does its condition ever become false? "
                       f"(a game that really needs more can raise `loop_rounds` under [limits] in ley.toml)", s.line)

    def x_Stop(self, s, fr):
        raise StopSignal(s.line)

    def x_Skip(self, s, fr):
        raise SkipSignal(s.line)

    def x_Todo(self, s, fr):
        text = self.render(s.text, fr)
        self.say(f"[TODO: {text}]")
        self.warn("N001", f"TODO in scene `{self.cur_scene}`: {text}")

    def x_After(self, s, fr):
        due = self.tick_no + s.count * self.unit_ticks_line(s.unit, s.line)
        self.sched_seq += 1
        self.sched.append((due, self.sched_seq, "body", s.body, Frame(dict(fr.locals), fr.self_obj)))

    def x_GainItem(self, s, fr):
        subj = self.eval(s.subject, fr)
        item = s.item
        if isinstance(item, A.Name) and item.id in self.traits:
            if not isinstance(subj, Obj):
                raise LeyError(f"only a person or thing can gain the trait `{item.id}`", s.line)
            if s.sign > 0:
                self.gain_trait(subj, item.id)
            elif item.id in subj.extra:
                subj.extra.remove(item.id)
            else:
                raise LeyError(f"`{subj}` cannot lose `{item.id}`: it was not gained while playing", s.line)
            return
        v = self.eval(item, fr)
        if isinstance(subj, list):
            if s.sign > 0:
                subj.append(v)
            elif v in subj:
                subj.remove(v)
            else:
                raise LeyError(f"{fmt(v)} is not in the list, so it cannot be lost", s.line)
        elif isinstance(subj, OSet):
            subj.add(v) if s.sign > 0 else subj.discard(v)
        elif isinstance(subj, Counter):
            subj.d[v] = max(0, subj.d.get(v, 0) + s.sign)
        else:
            raise LeyError("`gains` and `loses` work on a number, a list, a set, a counter, or a trait on a person", s.line)

    def gain_trait(self, obj, tname):
        if tname in obj.extra or tname in self.types[obj.type]["decl"].traits:
            return
        for f in self.traits[tname].fields:
            if f.name not in obj.fields:
                obj.fields[f.name] = self.eval(f.value, Frame(self_obj=obj)) if f.value is not None else None
        obj.extra.append(tname)

    def triggers_of(self, obj):
        return self.types[obj.type]["triggers"] + [tr for tn in obj.extra for tr in self.traits[tn].triggers]

    def x_Match(self, s, fr):
        v = self.eval(s.subject, fr)
        for exprs, body in s.arms:
            if any(self.match_one(self.eval(e, fr), v) for e in exprs):
                return self.exec_block(body, fr)
        self.exec_block(s.orelse, fr)

    @staticmethod
    def match_one(pattern, v):
        """An arm that is a range (`1..5`) matches any number inside it; any other arm matches an equal value."""
        if isinstance(pattern, range):
            return isinstance(v, (int, float)) and not isinstance(v, bool) and pattern.start <= v <= pattern.stop - 1
        return pattern == v

    def x_FirstTime(self, s, fr):
        key = (s.site, self.cur_scene)
        if key not in self.first_seen:
            self.first_seen.add(key)
            self.exec_block(s.body, fr)
        else:
            self.exec_block(s.orelse, fr)

    def x_Takes(self, s, fr):
        self.cost += s.n * self.unit_ticks_line(s.unit, s.line)

    def unit_ticks_line(self, unit, line):
        try:
            return self.unit_ticks(unit)
        except LeyError as e:
            raise LeyError(str(e).split(": ", 1)[-1], line) from None

    def x_Return(self, s, fr):
        raise ReturnSignal(self.eval(s.value, fr) if s.value is not None else None)

    def x_Continue(self, s, fr):
        raise ContinueSignal()

    def x_Finish(self, s, fr):
        self.ending = self.render(s.text, fr) if s.text else "(unnamed ending)"
        self.finished = True
        raise FinishSignal()

    def x_Force(self, s, fr):
        if not self.cfg.allow_force:
            raise LeyError("`force next` is switched off. Add `allow_force = true` under [project] in ley.toml to use it", s.line)
        if s.name not in self.scenes:
            raise LeyError(f"no scene called `{s.name}`; {self._hint(s.name, self.scenes)}", s.line)
        self.forced = (s.name, [self.eval(a, fr) for _, a in s.args])

    def x_Fire(self, s, fr):
        if s.name not in self.events:
            raise LeyError(f"no event called `{s.name}`; {self._hint(s.name, self.events)}", s.line)
        args = [self.eval(a, fr) for _, a in s.args]
        if s.after is None and s.at is None:
            self.queue.append((s.name, args))
            return
        if s.after is not None:
            due = self.tick_no + s.after[0] * self.unit_ticks_line(s.after[1], s.line)
        else:
            unit, expr = s.at
            if unit != self.cfg.tick_name:
                raise LeyError(f"`at` needs the game clock's name (`{self.cfg.tick_name}`), not `{unit}`", s.line)
            due = self.eval(expr, fr) - self.cfg.start
        self.sched_seq += 1
        self.sched.append((due, self.sched_seq, "fire", s.name, args))

    in_call = False
    hints = []

    def x_CallScene(self, s, fr):
        if s.name not in self.scenes:
            raise LeyError(f"no scene called `{s.name}`; {self._hint(s.name, self.scenes)}", s.line)
        args = [(nm, self.eval(a, fr)) for nm, a in s.args]
        self.depth += 1
        if self.depth > self.cfg.call_depth:
            self.depth = 0
            raise LeyError(f"scene `{s.name}` is called from inside itself too deeply ({self.cfg.call_depth} levels; "
                           f"if a loop is meant, use `repeat` or `while`; a game that really needs more can raise `call_depth` under [limits] in ley.toml)", s.line)
        prev, self.in_call = self.in_call, True
        try:
            self.run_scene(self.scenes[s.name], args, s.line)
        finally:
            self.in_call = prev
            self.depth = max(0, self.depth - 1)

    def hub_entries(self, s, fr):
        """The options of a hub as (option, bindings, key). A `for each` option becomes one entry per item (that passes
        its `where`); the key says which item it is, so `once` hides only that one."""
        out = []
        for o in s.options:
            if o.each is None:
                out.append((o, None, id(o)))
                continue
            names, src, where = o.each
            for nm in names:
                self.check_loop_name(nm, fr, o.line)
            for idx, item in enumerate(self.source_items(self.eval(src, fr))):
                if len(names) == 1:
                    b = {names[0]: item}
                else:
                    if len(item) != len(names):
                        raise LeyError(f"cannot unpack {len(item)} values into {len(names)} names", o.line)
                    b = dict(zip(names, item))
                fr.locals.update(b)
                if where is not None and not self.eval(where, fr):
                    continue
                try:
                    key = (id(o), item)
                    hash(key)
                except TypeError:
                    key = (id(o), idx)
                out.append((o, b, key))
        return out

    def x_Hub(self, s, fr):
        if not s.loop:                       # `choice`: one pick, then the story goes on
            self.menu_round(s, fr)
            return
        for _ in range(self.cfg.hub_rounds):
            self.menu_round(s, fr)
            self.settle()
        raise LeyError(f"this hub has been shown {self.cfg.hub_rounds} times in a row; is there an option that ends it with `return`? "
                       f"(or raise `hub_rounds` under [limits] in ley.toml)", s.line)

    def menu_round(self, s, fr):
        """Show the options once and run the one that is picked (or the `else` when nothing can be picked)."""
        word = "hub" if s.loop else "choice"

        def at(e):                      # bind a generated option's item, then hand the entry back
            if e[1]:
                fr.locals.update(e[1])
            return e[0]
        avail, locked, fallback = [], [], None
        for e in self.hub_entries(s, fr):
            o = at(e)
            if o.fallback:
                fallback = o
                continue
            if not (o.guard is None or self.eval(o.guard, fr)):
                continue
            once = o.once or s.once_each
            if once and e[2] in self.used_options:
                if o.greyed:
                    locked.append((self.render(o.text, fr), "used"))
                continue
            if o.needs is None or self.eval(o.needs, fr):
                avail.append((e, self.render(o.text, fr), self.render(o.hint, fr) if o.hint else None))
            else:
                locked.append((self.render(o.text, fr), self.lock_reason(o.needs)))
        self.locked = locked
        if self.hub_log is not None:
            for o in s.options:
                if not o.fallback:
                    self.hub_log["declared"].add((o.line, option_label(o.text)))
            for e, _, _ in avail:
                self.hub_log["offered"].add((e[0].line, option_label(e[0].text)))
        if not avail:
            if fallback is not None:
                self.exec_block(fallback.body, fr)
                return
            raise LeyError(f"every option of this {word} is switched off, locked or used up, so the player is stuck "
                           f"(an `else` option at the end can say what happens then)", s.line)
        texts = [a[1] for a in avail]
        self.hints = [a[2] for a in avail]
        k = self.choose_option(texts)
        e = avail[k][0]
        o = at(e)
        if self.hub_log is not None:
            self.hub_log["chosen"].add((o.line, option_label(o.text)))
        if o.once or s.once_each:
            self.used_options.add(e[2])
        self.picked_label = o.label or ""
        self.picked_n = k + 1
        self.exec_block(o.body, fr)

    @staticmethod
    def lock_reason(cond):
        """Why an option is locked, in a few words: `needs "key" in bag` says `needs key`."""
        if isinstance(cond, A.Compare) and cond.op == "in" and isinstance(cond.l, A.Text) and all(isinstance(p, A.Lit) for p in cond.l.parts):
            return "needs " + "".join(p.s for p in cond.l.parts)
        return "locked"

    def choose_option(self, texts):
        if self.chooser is None:
            k = self.rngs["player"].randrange(len(texts))
        else:
            k = self.chooser(texts, self)
        self.pick_log.append(texts[k])
        self.answer_marks.append(len(self.answers_log))
        self.choice_log.append(k + 1)         # the save file is this list plus the seed (the language is deterministic)
        self.say("  > " + texts[k])
        return k

    def ask_text(self, prompt, samples, blank=False):
        """Ask the player to type something. A saved or scripted answer is used first; a person at the keyboard is asked;
        otherwise the seeded player picks one of `samples`."""
        self.say(prompt)
        if self.answer_queue:
            text = self.answer_queue.pop(0)
        elif self.live_ask:
            while True:
                try:
                    text = input("> ").strip()
                except EOFError:
                    raise SystemExit(0)
                if text == "quit":
                    raise SystemExit(0)
                if text or blank:
                    break
                print("  Please type something.")
        else:
            text = samples[self.rngs["player"].randrange(len(samples))]
        text = clean_answer(text, self.cfg.answer_chars)
        if not text and not blank:
            text = samples[0]            # a saved or scripted answer that is empty once cleaned: use a sample instead of nothing
        self.answers_log.append(text)
        self.say("  > " + text)
        return text

    # ------------------------------------------------------- scenes
    def run_scene(self, scene, args, line):
        names = [p.name for p in scene.params]
        pos = [v for nm, v in args if nm is None]
        named = {nm: v for nm, v in args if nm is not None}
        fr = Frame()
        for nm, v in zip(names, pos):
            fr.locals[nm] = v
        for nm, v in named.items():
            if nm not in names:
                raise LeyError(f"scene `{scene.name}` has no parameter `{nm}`; {self._hint(nm, names)}", line)
            fr.locals[nm] = v
        for p in scene.params:
            if p.name not in fr.locals:
                if p.default is None:
                    raise LeyError(f"scene `{scene.name}` needs a value for `{p.name}`", line)
                fr.locals[p.name] = self.eval(p.default, fr)
        if scene.takes is None:
            if not self.in_call:
                self.cost += 1          # only scenes the director picks cost a tick by default
        else:
            self.cost += scene.takes[0] * self.unit_ticks_line(scene.takes[1], scene.line)
        self.played.add(scene.name)
        self.visits[scene.name] += 1
        self.times[("scene", scene.name)] += 1
        self.last[("scene", scene.name)] = self.tick_no
        prev = self.cur_scene
        self.cur_scene = scene.name
        returned = False
        try:
            self.exec_block(scene.body, fr)
        except ReturnSignal:
            returned = True
        finally:
            self.cur_scene = prev
        return returned

    # ------------------------------------------------------ the loop
    def run_tick_rules(self):
        entries = list(self.rules)
        seq = len(entries)
        for obj in self.inst_order:
            for tr in self.triggers_of(obj):
                entries.append((0, seq, tr, obj, obj.type))
                seq += 1
        entries.sort(key=lambda e: (-e[0], e[1]))
        for _, _, tr, obj, name in entries:
            if tr.kind != "every":
                continue
            period = tr.count * self.unit_ticks_line(tr.unit, tr.line)
            if period <= 0:
                raise LeyError("`every` needs a time of at least 1", tr.line)
            if self.tick_no % period:
                continue
            if not self.may_run(tr, obj):
                continue
            self.run_trigger(tr, obj, {})
            self.process_events()

    def run_due(self):
        due = sorted((i for i in self.sched if i[0] <= self.tick_no), key=lambda i: (i[0], i[1]))
        self.sched = [i for i in self.sched if i[0] > self.tick_no]
        for _, _, kind, what, extra in due:
            if kind == "fire":
                self.queue.append((what, extra))
            else:
                self.say(f"--- after ({self.cfg.tick_name} {self.tick_no + self.cfg.start}) ---")
                self.exec_block(what, extra)
            self.process_events()

    def may_run(self, tr, obj):
        key = (id(tr), id(obj) if obj else 0)
        if tr.cooldown:
            ticks = tr.cooldown[0] * self.unit_ticks_line(tr.cooldown[1], tr.line)
            last = self.cd.get(key)
            if last is not None and self.tick_no - last < ticks:
                return False
        if tr.chance is not None and self.site_rng(("rule", tr.rule, tr.line, obj.ident if obj is not None else "")).random() >= tr.chance:
            return False
        self.cd[key] = self.tick_no
        if tr.rule:
            self.times[("rule", tr.rule)] += 1
            self.last[("rule", tr.rule)] = self.tick_no
        return True

    def scene_cooling(self, sc):
        if not sc.cooldown:
            return False
        last = self.last.get(("scene", sc.name))
        return last is not None and self.tick_no - last < sc.cooldown[0] * self.unit_ticks_line(sc.cooldown[1], sc.line)

    def run_trigger(self, tr, obj, bound):
        fr = Frame(dict(bound), obj)
        if tr.each_var:
            for item in list(self.eval(tr.each_expr, fr)):
                fr.locals[tr.each_var] = item
                self.exec_block(tr.body, fr)
        else:
            self.exec_block(tr.body, fr)

    def process_events(self):
        n = 0
        while self.queue:
            n += 1
            if n > 1000:
                self.queue.clear()
                raise LeyError("events keep firing each other (more than 1000); is there a loop?", 0)
            name, args = self.queue.pop(0)
            entries = [(p, i, tr, None) for p, i, tr, _, _ in self.rules]
            seq = len(entries)
            for obj in self.inst_order:
                for tr in self.triggers_of(obj):
                    entries.append((0, seq, tr, obj))
                    seq += 1
            entries.sort(key=lambda e: (-e[0], e[1]))
            self.times[("event", name)] += 1
            self.last[("event", name)] = self.tick_no
            for _, _, tr, obj in entries:
                if tr.kind == "on" and tr.event == name:
                    if not self.may_run(tr, obj):
                        continue
                    bound = dict(zip(tr.event_params, args))
                    self.run_trigger(tr, obj, bound)
            for sn in self.scene_order:
                sc = self.scenes[sn]
                if sc.on_event == name:
                    self.pending.append((sc.priority, len(self.pending), sc, list(args)))

    def site_rng(self, site):
        """Each `chance` has its own random stream, so adding or removing one never changes another's results."""
        r = self.site_rngs.get(site)
        if r is None:
            r = self.site_rngs[site] = LeyRandom(f"{self.cfg.seed}:chance:{site}")
        return r

    def candidates(self):
        eligible = []
        fr = Frame()
        for name in self.scene_order:
            sc = self.scenes[name]
            if sc.sequence:
                if name in self.played:
                    continue
                order = self.seq[sc.sequence]
                if any(x not in self.played for x in order[:order.index(name)]):
                    continue
                if sc.when is None or self.eval(sc.when, fr):
                    eligible.append(sc)
                continue
            if sc.when is None or (sc.once and name in self.played):
                continue
            if sc.params:
                continue
            if self.eval(sc.when, fr) and not self.scene_cooling(sc):
                eligible.append(sc)
        # Best priority first. `chance` is rolled only for scenes in the group being looked at, each on its own stream.
        for pr in sorted({sc.priority for sc in eligible}, reverse=True):
            group = [sc for sc in eligible if sc.priority == pr]
            passed = [sc for sc in group if sc.chance is None or self.site_rng(("scene", sc.name)).random() < sc.chance]
            if passed:
                return sorted(passed, key=lambda sc: sc.name)     # ties never depend on file names or order
        return []

    def choose_scene(self):
        if self.forced:
            name, args = self.forced
            self.forced = None
            return self.scenes[name], args
        c = self.candidates()
        if not c:
            return None, []
        return (c[0] if len(c) == 1 else self.rngs["director"].choice(c)), []

    def play(self, sc, args, triggered=False):
        self.scene_count += 1
        self.say(f"--- {sc.name} ({self.cfg.tick_name} {self.tick_no + self.cfg.start}){' [triggered]' if triggered else ''} ---")
        prev_call, self.in_call = self.in_call, triggered     # triggered scenes cost 0 unless they say `takes`
        try:
            if not self.run_scene(sc, [(None, a) for a in args], sc.line) and not sc.sequence and not triggered:
                self.warn("F007", f"scene `{sc.name}` ran to its end with no hub, `continue`, `return` or `finish_game`; treated as `continue`")
        except ContinueSignal:
            pass
        except FinishSignal:
            pass
        except StopSignal as e:
            raise LeyError("`stop` and `skip` only work inside a loop (`for each`, `repeat`, `while`)", e.line) from None
        finally:
            self.in_call = prev_call
        self.process_events()
        self.settle()

    def step(self):
        """Play one scene chosen by the director. Returns False when the game cannot go on."""
        sc, args = self.choose_scene()
        if sc is None:
            self.stop = "stuck"
            return False
        self.play(sc, args)
        return True

    def drain(self, max_scenes):
        """Play scenes started by `whenever` / `on event`, best priority first, before time moves on."""
        while self.pending and not self.finished and self.scene_count < max_scenes:
            self.pending.sort(key=lambda x: (-x[0], x[1]))
            _, _, sc, args = self.pending.pop(0)
            if (sc.once and sc.name in self.played) or self.scene_cooling(sc):
                continue
            self.play(sc, args, triggered=True)

    # ---- state-based triggers: `whenever` fires when its condition turns from false to true
    def watchers(self):
        out, seq = [], 0
        for prio, _, tr, _, name in self.rules:
            if tr.kind == "whenever":
                out.append((prio, seq, "rule", tr, None))
                seq += 1
        for obj in self.inst_order:
            for tr in self.triggers_of(obj):
                if tr.kind == "whenever":
                    out.append((0, seq, "rule", tr, obj))
                    seq += 1
        for name in self.scene_order:
            sc = self.scenes[name]
            if sc.whenever is not None:
                out.append((sc.priority, seq, "scene", sc, None))
                seq += 1
        return out

    def check_watchers(self, record_only=False):
        fired = []
        for prio, seq, kind, ref, obj in self.watchers():
            if kind == "scene":
                combos = [({}, None, ref.whenever)]
            else:
                if ref.each_var:
                    combos = [({ref.each_var: it}, it, ref.cond) for it in list(self.eval(ref.each_expr, Frame({}, obj)))]
                else:
                    combos = [({}, None, ref.cond)]
            for loc, item, cond in combos:
                truth = bool(self.eval(cond, Frame(dict(loc), obj)))
                key = (id(ref), id(obj) if obj else 0, id(item) if item is not None else 0)
                was = self.prev.get(key, False)
                self.prev[key] = truth
                if truth and not was and not record_only:
                    fired.append((-prio, seq, kind, ref, obj, loc))
        return sorted(fired, key=lambda f: (f[0], f[1]))

    def baseline(self):
        self.check_watchers(record_only=True)

    def expire_untils(self):
        """`until` effects end at a settle point (never in the middle of a line), judged on base values."""
        if not self.temp:
            return
        self.raw += 1
        try:
            for t in self.temp:
                if t["until"] is not None and not t["done"] and self.eval(t["until"][0], t["until"][1]):
                    t["done"] = True
        finally:
            self.raw -= 1
        self.eff_dirty = True

    def settle(self):
        """Like Magic's state-based actions: check every `whenever`, run what fired, and repeat until calm."""
        if self.settling:
            return
        self.settling = True
        try:
            for _ in range(self.cfg.settle_rounds):
                self.expire_untils()
                fired = self.check_watchers()
                if not fired:
                    return
                for _, _, kind, ref, obj, loc in fired:
                    if kind == "rule":
                        if self.may_run(ref, obj):
                            self.exec_block(ref.body, Frame(dict(loc), obj))
                    else:
                        self.pending.append((ref.priority, len(self.pending), ref, []))
                self.process_events()
            raise LeyError(f"`whenever` triggers keep firing each other ({self.cfg.settle_rounds} rounds); is there a loop?", 0)
        finally:
            self.settling = False

    def run(self, max_scenes=None):
        import sys
        sys.setrecursionlimit(max(sys.getrecursionlimit(), 12000))
        try:
            return self._run(max_scenes or self.cfg.scenes)
        except RecursionError:
            raise LeyError("something is nested too deeply (text inside text inside text, or a grammar that keeps calling itself); `call_depth` under [limits] in ley.toml does not change this", 0) from None

    def _run(self, max_scenes):
        first = True
        if self.cfg.title:
            self.say(f"== {self.cfg.title}" + (f" by {self.cfg.author}" if self.cfg.author else "") + " ==")
        self.baseline()
        self.process_events()
        self.settle()
        while not self.finished:
            if self.scene_count >= max_scenes:
                self.stop = "runaway"
                break
            if not first:
                adv, self.cost = self.cost, 0
                for _ in range(max(adv, 0)):
                    self.tick_no += 1
                    self.eff_dirty = True
                    self.run_tick_rules()
                    self.run_due()
                    self.settle()
            first = False
            self.drain(max_scenes)
            if self.finished:
                break
            if not self.step():
                break
            self.drain(max_scenes)
        if self.finished:
            self.stop = "finished"
        return self


# --------------------------------------------------------------- builtins
def _num(x, line):
    return x


def b_tick(g, a, k, line):
    return g.tick_no


def b_elapsed(g, a, k, line):
    return g.tick_no // g.unit_ticks_line(a[0], line)


def b_every_nth(g, a, k, line):
    return (g.tick_no + g.cfg.start) % a[0] == 0       # true on day 5, 10, 15, ...


def b_roll(g, a, k, line):
    if len(a) != 2 or a[0] < 1 or a[1] < 1:
        raise LeyError("`roll(count, sides)` needs two whole numbers of at least 1", line)
    return sum(g.rngs["dice"].randint(1, a[1]) for _ in range(a[0]))


def b_random_int(g, a, k, line):
    if a[0] > a[1]:
        raise LeyError("`random_int(low, high)` needs low to be at most high", line)
    return g.rngs["dice"].randint(a[0], a[1])


def b_sum(g, a, k, line):
    total = 0
    for x in _items(a, line, "sum"):       # one fixed order, one number at a time: the same on every Python version
        total = total + x
    return total


def b_chance(g, a, k, line):
    if len(a) != 1 or isinstance(a[0], bool) or not isinstance(a[0], (int, float)) or not 0 <= a[0] <= 1:
        raise LeyError("`chance(...)` needs a percentage from 0% to 100%, for example `chance(30%)`", line)
    return g.rngs["dice"].random() < a[0]


def _to_number(kind, a, line):
    if kind is int and isinstance(a[0], float) and a[0] != int(a[0]):
        raise LeyError(f"`int({fmt(a[0])})` would have to throw away the part after the point. Say which way: "
                       f"`round(...)`, `floor(...)` or `ceil(...)`", line)
    try:
        if kind is int and isinstance(a[0], str) and a[0].strip().lstrip("-").replace(".", "", 1).isdigit() and "." in a[0]:
            raise ValueError
        return kind(a[0])
    except (ValueError, TypeError):
        what = "a whole number" if kind is int else "a number"
        raise LeyError(f"cannot turn {fmt(a[0])} into {what}" + ("; for a number with a point use `double(...)`, then `round(...)`" if kind is int else ""), line) from None


def b_weighted_pick(g, a, k, line):
    if not a[0]:
        raise MissingError("`weighted_pick` needs at least one item", line)
    keys = list(a[0])
    return keys[g.rngs["dice"].weighted([a[0][x] for x in keys])]


def b_length(g, a, k, line):
    return len(a[0])


def _best(g, a, k, line, which):
    name = "max" if which > 0 else "min"
    if len(a) == 1:
        c = a[0]
        if isinstance(c, dict):
            c = list(c)
        items = list(c)
        if not items:
            if "default" in k:
                return k["default"]
            raise MissingError(f"`{name}` of nothing: the list or query is empty. Give a fallback with `{name}(..., default=0)`", line)
        keys = getattr(c, "keys", None)
        if keys is not None:                       # query with `by`: gives the item, first wins ties
            best = 0
            for i in range(1, len(items)):
                if (keys[i] - keys[best]) * which > 0:
                    best = i
            return items[best]
        return max(items) if which > 0 else min(items)
    return max(a) if which > 0 else min(a)


def b_min(g, a, k, line):
    return _best(g, a, k, line, -1)


def b_max(g, a, k, line):
    return _best(g, a, k, line, 1)


def _items(a, line, what):
    if len(a) != 1:
        raise LeyError(f"`{what}` takes one list or query, for example `{what}(n in Npc where n.mood < 20)`", line)
    c = a[0]
    return list(c) if not isinstance(c, dict) else list(c.items())


def b_count(g, a, k, line):
    return len(_items(a, line, "count"))


def b_any(g, a, k, line):
    items = _items(a, line, "any")
    return len(items) > 0 if isinstance(a[0], QList) else any(items)


def b_none(g, a, k, line):
    items = _items(a, line, "none")
    return len(items) == 0 if isinstance(a[0], QList) else not any(items)


def b_all(g, a, k, line):
    items = _items(a, line, "all")
    return len(items) == a[0].total if isinstance(a[0], QList) else all(items)


def b_average(g, a, k, line):
    items = _items(a, line, "average")
    if not items:
        if "default" in k:
            return k["default"]
        raise MissingError("`average` of nothing: the list is empty. Give a fallback with `average(..., default=0)`", line)
    total = 0
    for x in items:                  # one fixed order, one number at a time (Python's own sum() changed in 3.12)
        total = total + x
    return total / len(items)


def b_median(g, a, k, line):
    items = sorted(_items(a, line, "median"))
    if not items:
        raise MissingError("`median` of nothing: the list is empty", line)
    m = len(items) // 2
    return items[m] if len(items) % 2 else (items[m - 1] + items[m]) / 2


def b_sorted(g, a, k, line):
    c = a[0]
    items = list(c)
    keys = getattr(c, "keys", None)
    rev = bool(k.get("reverse", False))
    if keys is not None:
        order = sorted(range(len(items)), key=lambda i: keys[i], reverse=rev)   # stable
        return [items[i] for i in order]
    return sorted(items, reverse=rev)


def _num(x):
    return int(x) if isinstance(x, float) and x == int(x) and abs(x) < 1e15 else x


def b_rand(g, a, k, line):
    if len(a) != 2:
        raise LeyError("`rand(low, high)` needs two numbers, for example `rand(1, 6)`", line)
    lo, hi = a
    if lo > hi:
        raise LeyError(f"`rand({lo}, {hi})`: the low end is higher than the high end", line)
    if isinstance(lo, int) and isinstance(hi, int):
        return g.rngs["dice"].randint(lo, hi)
    return lo + (hi - lo) * g.rngs["dice"].random()


def _normal(g, mean, sd):
    r = g.rngs["dice"]
    u1, u2 = 1.0 - r.random(), r.random()
    return mean + sd * math.sqrt(-2.0 * rng_ln(u1)) * rng_cos(TWO_PI * u2)


def b_bell(g, a, k, line):
    if len(a) != 2 or a[0] > a[1]:
        raise LeyError("`bell(low, high)` needs two numbers, low first, for example `bell(1, 100)`", line)
    lo, hi = a
    for _ in range(100):
        v = _normal(g, (lo + hi) / 2, (hi - lo) / 6)
        if lo - 0.5 <= v <= hi + 0.5:
            break
    else:
        v = (lo + hi) / 2
    if isinstance(lo, int) and isinstance(hi, int):
        return max(lo, min(hi, round_half_away(v)))
    return max(lo, min(hi, v))


def b_normal(g, a, k, line):
    if len(a) != 2 or a[1] < 0:
        raise LeyError("`normal(mean, spread)` needs an average and a spread of 0 or more", line)
    v = _normal(g, a[0], a[1])
    return round_half_away(v) if isinstance(a[0], int) and isinstance(a[1], int) else v


def b_poisson(g, a, k, line):
    if len(a) != 1 or a[0] < 0 or a[0] > 500:
        raise LeyError("`poisson(average)` needs an average between 0 and 500", line)
    limit, n, p = rng_exp(-a[0]), 0, 1.0
    r = g.rngs["dice"]
    while True:
        p *= r.random()
        if p <= limit:
            return n
        n += 1


def b_exponential(g, a, k, line):
    if len(a) != 1 or a[0] <= 0:
        raise LeyError("`exponential(average)` needs an average above 0", line)
    return -a[0] * rng_ln(1.0 - g.rngs["dice"].random())


def b_triangle(g, a, k, line):
    if len(a) != 3 or not (a[0] <= a[2] <= a[1]):
        raise LeyError("`triangle(low, high, likeliest)` needs low <= likeliest <= high", line)
    lo, hi, mode = a
    u = g.rngs["dice"].random()
    c = (mode - lo) / (hi - lo) if hi > lo else 0
    v = lo + math.sqrt(u * (hi - lo) * (mode - lo)) if u < c else hi - math.sqrt((1 - u) * (hi - lo) * (hi - mode))
    return round_half_away(v) if all(isinstance(x, int) for x in a) else v


def b_low(g, a, k, line):
    return min(b_rand(g, a, k, line), b_rand(g, a, k, line))


def b_high(g, a, k, line):
    return max(b_rand(g, a, k, line), b_rand(g, a, k, line))


# ---- text helpers
def b_plural(g, a, k, line):
    if len(a) not in (2, 3):
        raise LeyError('`plural(count, "word")` or `plural(count, "mouse", "mice")`', line)
    n, word = a[0], a[1]
    if n == 1:
        return word
    if len(a) == 3:
        return a[2]
    if word.endswith(("s", "x", "z", "ch", "sh")):
        return word + "es"
    if word.endswith("y") and len(word) > 1 and word[-2] not in "aeiou":
        return word[:-1] + "ies"
    return word + "s"


def uses_an(w):
    """Does `w` take "an" in front of it? Goes by how the word sounds, not just its first letter:
    an hour, a university, an FBI agent, a UK team, an 8, an 11th, an x-ray, a unicorn, an unimportant thing."""
    n = 0
    while n < len(w) and not w[n].isalnum():
        n += 1
    s = w[n:]
    if not s:
        return False
    if s[0].isdigit():
        d = ""
        for c in s:
            if not c.isdigit():
                break
            d += c
        return d[0] == "8" or d in ("11", "18")
    t = ""
    for c in s:
        if not c.isalpha():
            break
        t += c
    rest = s[len(t):]
    if len(t) == 1 and (rest == "" or rest[0] in "-'.)"):
        return t.lower() in "aefhilmnorsx"
    if 2 <= len(t) <= 3 and t.isupper():
        return t[0] in "AEFHILMNORSX"
    low = t.lower()
    if low.startswith(("hour", "honest", "honor", "honour", "heir")):
        return True
    if low.startswith("uni") and low[3:4] not in ("m", "n", "d"):
        return False
    if low.startswith(("eu", "ew", "one", "once", "ubiq", "use", "usu", "uten", "utop", "util", "uku", "ura", "uri", "uro")):
        return False
    return low[:1] in "aeiou" and low != ""


def b_a(g, a, k, line):
    w = a[0]
    if not isinstance(w, str):
        raise LeyError(f"`article` needs text, not {fmt(w)}", line)
    return ("an " if uses_an(w) else "a ") + w


def b_the(g, a, k, line):
    return "the " + a[0]


def _join(items, word):
    items = [fmt(x) for x in items]
    if not items:
        return ""
    if len(items) == 1:
        return items[0]
    return ", ".join(items[:-1]) + f" {word} " + items[-1]


def b_join_and(g, a, k, line):
    return _join(list(a[0]), "and")


def b_join_or(g, a, k, line):
    return _join(list(a[0]), "or")


_ONES = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split()
_TENS = "_ _ twenty thirty forty fifty sixty seventy eighty ninety".split()


def _words(n):
    if n < 0:
        return "minus " + _words(-n)
    if n < 20:
        return _ONES[n]
    if n < 100:
        return _TENS[n // 10] + ("-" + _ONES[n % 10] if n % 10 else "")
    if n < 1000:
        return _ONES[n // 100] + " hundred" + (" and " + _words(n % 100) if n % 100 else "")
    if n < 1000000:
        return _words(n // 1000) + " thousand" + (" " + _words(n % 1000) if n % 1000 else "")
    return str(n)


def b_words(g, a, k, line):
    if not isinstance(a[0], int):
        raise LeyError("`words(n)` needs a whole number", line)
    return _words(a[0])


def b_ordinal(g, a, k, line):
    n = a[0]
    if not isinstance(n, int):
        raise LeyError("`ordinal(n)` needs a whole number", line)
    suf = "th" if 10 <= n % 100 <= 20 else {1: "st", 2: "nd", 3: "rd"}.get(n % 10, "th")
    return f"{n}{suf}"


# ---- skill checks
def b_check_chance(g, a, k, line):
    if len(a) != 2:
        raise LeyError("`check_chance(skill, difficulty)` needs two numbers", line)
    skill = max(a[0]) if isinstance(a[0], (list, QList)) else a[0]
    skill += k.get("bonus", 0)
    if g.cfg.check_model == "d20":
        need = a[1] - skill                      # roll d20 + skill >= difficulty
        wins = max(0, min(20, 21 - need))
        return int(wins * 5)
    return int(max(5, min(95, 50 + (skill - a[1]) * 5)))


def b_check(g, a, k, line):
    pct = b_check_chance(g, a, k, line)
    return g.rngs["dice"].randint(1, 100) <= pct


def b_scenes(g, a, k, line):
    tag = a[0] if a else k.get("tag")
    if tag is None:
        return [Happening("scene", n) for n in g.scenes]
    return [Happening("scene", n) for n, sc in g.scenes.items() if tag in sc.tags]


def b_pick_where(g, a, k, line):
    raise LeyError("use `pick()` on a list or query, for example `(n in Npc where n.mood < 20).pick()`", line)


def b_clamp(g, a, k, line):
    return max(a[1], min(a[2], a[0]))


def b_round(g, a, k, line):
    return round_half_away(a[0])


def b_related(g, a, k, line):
    rel, thing = a
    if not isinstance(rel, Relation):
        raise LeyError("`related(...)` needs a relation as its first value", line)
    d = rel.decl
    out = {}
    if g.is_a(thing, d.a):
        others = g.instances_of(d.b)
    else:
        others = g.instances_of(d.a)
    if d.symmetric:
        others = g.instances_of(d.a) + [o for o in g.instances_of(d.b) if not g.is_a(o, d.a)]
    for o in others:
        if o is not thing:
            out[o] = rel.get(thing, o) if g.is_a(thing, d.a) or d.symmetric else rel.get(o, thing)
    return out


def b_assert(g, a, k, line):
    if not a[0]:
        raise LeyError("assert failed: " + (fmt(a[1]) if len(a) > 1 else "condition was false"), line)


def _simple(f):
    return lambda g, a, k, line: f(*a)




# ---- who knows what, what NPCs want, achievements ------------------------------------------------
def _knows_set(o, line, what):
    if not isinstance(o, Obj) or not isinstance(o.fields.get("knows"), OSet):
        raise LeyError(f"`{what}` needs an entity with a `knows` set, not {fmt(o)}", line)
    return o.fields["knows"]


def b_who_knows(g, a, k, line):
    if len(a) != 1:
        raise LeyError("`who_knows(fact)` takes one fact", line)
    return [o for o in g.inst_order if isinstance(o.fields.get("knows"), OSet) and a[0] in o.fields["knows"]]


def b_tell(g, a, k, line):
    if len(a) != 3:
        raise LeyError("`tell(speaker, listener, fact)` takes three values", line)
    speaker, listener = _knows_set(a[0], line, "tell"), _knows_set(a[1], line, "tell")
    if a[2] not in speaker or a[2] in listener:
        return False
    listener.add(a[2])
    return True


def _obj_fn(g, o, name):
    fn = g.types[o.type].get("fns", {}).get(name)
    if fn is None:
        for tn in o.extra:
            fn = next((x for x in g.traits[tn].fns if x.name == name), None)
            if fn:
                break
    return fn


def _wants(g, o, line, what):
    """[(name, score)] for every `want_<name>()` of this entity, sorted by name."""
    if not isinstance(o, Obj):
        raise LeyError(f"`{what}` needs an entity, not {fmt(o)}", line)
    names = set(n for n in g.types[o.type].get("fns", {}) if n.startswith("want_"))
    for tn in o.extra:
        names.update(x.name for x in g.traits[tn].fns if x.name.startswith("want_"))
    out = []
    for n in sorted(names):
        if _obj_fn(g, o, "do_" + n[5:]) is None:
            raise LeyError(f"`{n}` has no matching `do_{n[5:]}` to carry the action out", line)
        s = g.call_fn(_obj_fn(g, o, n), [], {}, Frame(self_obj=o), line)
        if isinstance(s, bool) or not isinstance(s, (int, float)):
            raise LeyError(f"`{n}` must give a number (higher means more wanted; 0 or less means not now), not {fmt(s)}", line)
        out.append((n[5:], s))
    return out


def b_scores(g, a, k, line):
    return [(n, s) for n, s in _wants(g, a[0], line, "scores")] if len(a) == 1 else _bad("scores(who)", line)


def _bad(sig, line):
    raise LeyError(f"`{sig}` takes one entity", line)


def _best_want(g, o, line, what):
    best = ("", 0)
    for n, s in _wants(g, o, line, what):
        if s > 0 and (best[0] == "" or s > best[1]):
            best = (n, s)
    return best[0]


def b_best_action(g, a, k, line):
    return _best_want(g, a[0], line, "best_action") if len(a) == 1 else _bad("best_action(who)", line)


def b_act(g, a, k, line):
    if len(a) != 1:
        _bad("act(who)", line)
    name = _best_want(g, a[0], line, "act")
    if name:
        g.call_fn(_obj_fn(g, a[0], "do_" + name), [], {}, Frame(self_obj=a[0]), line)
    return name


def _ach_name(g, a, line, what):
    if len(a) != 1 or not isinstance(a[0], str):
        raise LeyError(f"`{what}(\"name\")` takes the name of an achievement", line)
    if a[0] not in g.cfg.achievements:
        if g.cfg.achievements:
            raise LeyError(f"no achievement called \"{a[0]}\" is declared in ley.toml; {g._hint(a[0], g.cfg.achievements)}", line)
        raise LeyError(f"no achievement called \"{a[0]}\"; declare it as `{a[0]} = \"what it is for\"` under [achievements] in ley.toml", line)
    return a[0]


def b_achieve(g, a, k, line):
    name = _ach_name(g, a, line, "achieve")
    if name in g.unlocked:
        return False
    g.unlocked.append(name)
    title, points, _hidden = g.cfg.ach_meta.get(name, (name, 0, False))
    g.say(f"** Achievement unlocked: {title} - {g.cfg.achievements[name]}" + (f" (+{points})" if points else ""))
    return True


def b_achieved(g, a, k, line):
    return _ach_name(g, a, line, "achieved") in g.unlocked


def b_achievements(g, a, k, line):
    return list(g.unlocked)


def b_achievement_points(g, a, k, line):
    return sum(g.cfg.ach_meta.get(n, (n, 0, False))[1] for n in g.unlocked)


def b_bar(g, a, k, line):
    if not 2 <= len(a) <= 3 or not all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in a) or a[1] <= 0:
        raise LeyError("`bar(value, most)` or `bar(value, most, width)` draws a bar like [####------]; `most` must be above 0", line)
    width = int(a[2]) if len(a) == 3 else 10
    if width < 1:
        raise LeyError("the width of a `bar` must be at least 1", line)
    n = min(max(round_half_away(a[0] / a[1] * width), 0), width)
    return "[" + "#" * n + "-" * (width - n) + "]"



# ---- asking the player to type -------------------------------------------------------------------
DEFAULT_SAMPLES = ["Alex", "Sam", "Robin", "Jo"]


def _choice_label(x, line):
    if isinstance(x, str):
        return x
    if isinstance(x, Obj) and isinstance(x.fields.get("name"), str):
        return x.fields["name"]
    raise LeyError("`choose` shows each item as text, or by its `name` field. Give a list of text, or of characters/places with a `name`, "
                   "or give your own labels as a third list", line)


def b_choose(g, a, k, line):
    if len(a) not in (2, 3) or not isinstance(a[1], str):
        raise LeyError("`choose(items, \"question\")` takes a list of things to pick from and the question to show (and optionally a list of labels)", line)
    items = g.source_items(a[0]) if isinstance(a[0], (list, OSet)) else None
    if items is None:
        raise LeyError("`choose` needs a list or set of things to pick from, for example `choose([d for d in District], \"Where do you live?\")`", line)
    if not items:
        raise LeyError("`choose` was given nothing to pick from", line)
    if len(a) == 3:
        if not isinstance(a[2], list) or len(a[2]) != len(items) or not all(isinstance(x, str) for x in a[2]):
            raise LeyError("the labels given to `choose` must be a list of text, one for each item", line)
        labels = list(a[2])
    else:
        labels = [_choice_label(x, line) for x in items]
    g.say(a[1])
    return items[g.choose_option(labels)]


def _sheet_value(v):
    if type(v) is list or isinstance(v, OSet):
        return ", ".join(fmt(x) for x in v) if len(v) else "(nothing)"
    if type(v) is dict:
        return ", ".join(f"{fmt(k)}: {fmt(x)}" for k, x in v.items()) if v else "(nothing)"
    return fmt(v)


def stats_text(g, o):
    """What the player sees for `stats`: the game's own `fn stats_screen(who)` when it has one, else the plain sheet.
    Showing it must never change the game, so random streams and text variants are put back afterwards."""
    fn = g.fns.get("stats_screen")
    if fn is not None and len(fn.params) == 1 and not g.in_stats:
        import copy
        saved = (copy.deepcopy(g.rngs), dict(g.sites))
        g.in_stats = True
        try:
            r = g.call_fn(fn, [o], {}, Frame(), fn.line)
        finally:
            g.in_stats = False
            g.rngs, g.sites = saved
        if not isinstance(r, str):
            raise LeyError("`stats_screen` must return the text to show (use `return \"...\"`)", fn.line)
        return r
    return sheet_text(g, o)


def sheet_text(g, o):
    """A character sheet: the name, then every field in the order the kind declares them. Numbers with a range show it."""
    ranges = g.types[o.type]["ranges"]
    lines = [f"== {o.fields.get('name', o.ident or o.type)} ({o.type}) =="]
    for name, v in o.fields.items():
        if name == "name" or (name == "knows" and isinstance(v, OSet) and not v):
            continue
        r = ranges.get(name)
        lines.append(f"{name}: {_sheet_value(v)}" + (f"  ({fmt(r[0])}..{fmt(r[1])})" if r else ""))
    return "\n".join(lines)


def b_restart_game(g, a, k, line):
    if a:
        raise LeyError("`restart_game()` takes nothing; it ends this run and, when a person is playing, starts the story again from the top", line)
    g.restart = True
    g.ending = "(restart)"
    g.finished = True
    raise FinishSignal()


def b_ln(g, a, k, line):
    if len(a) != 1 or not isinstance(a[0], (int, float)) or isinstance(a[0], bool) or a[0] <= 0:
        raise LeyError("`ln(x)` takes one number above 0", line)
    return rng_ln(float(a[0]))


def b_log(g, a, k, line):
    if not 1 <= len(a) <= 2 or not all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in a) or a[0] <= 0:
        raise LeyError("`log(x)` takes a number above 0 (base 10), or `log(x, base)` with a base above 1", line)
    base = float(a[1]) if len(a) == 2 else 10.0
    if base <= 1:
        raise LeyError("the base of `log` must be above 1", line)
    return rng_ln(float(a[0])) / rng_ln(base)


def _enum_step(g, a, line, step, word):
    if len(a) != 1 or not isinstance(a[0], EnumVal):
        raise LeyError(f"`{word}(value)` takes a value of an enum, for example `{word}(Monday)`", line)
    vals = g.enums[a[0].enum].values
    i = vals.index(a[0].name.rsplit(".", 1)[-1]) if a[0].name.rsplit(".", 1)[-1] in vals else vals.index(a[0].name)
    return g.enum_vals[vals[(i + step) % len(vals)]] if vals[(i + step) % len(vals)] in g.enum_vals else a[0]


def b_next_value(g, a, k, line):
    return _enum_step(g, a, line, 1, "next_value")


def b_previous_value(g, a, k, line):
    return _enum_step(g, a, line, -1, "previous_value")


def b_checkpoint(g, a, k, line):
    if len(a) != 1 or not isinstance(a[0], str) or not a[0]:
        raise LeyError("`checkpoint(\"name\")` takes the name of the point; the player can go back to it with `back NAME`", line)
    g.checkpoints = [c for c in g.checkpoints if c[0] != a[0]] + [(a[0], len(g.choice_log), len(g.answers_log))]
    return None


def b_picked(g, a, k, line):
    if a:
        raise LeyError("`picked()` takes nothing; it gives the label (`\"text\" as label`) of the option the player last picked, or \"\" if it had none", line)
    return g.picked_label


def b_picked_number(g, a, k, line):
    if a:
        raise LeyError("`picked_number()` takes nothing; it gives the position (1, 2, 3...) of the option the player last picked", line)
    return g.picked_n


def b_sheet(g, a, k, line):
    if len(a) > 1:
        raise LeyError("`sheet(who)` takes one character; with nothing in the brackets it shows the player", line)
    who = a[0] if a else g.instances.get("player")
    if who is None:
        raise LeyError("`sheet()` shows the player, but this game has no player. Add `player Hero` (a kind you wrote) near the top, "
                       "or give a character: `sheet(ann)`", line)
    if not isinstance(who, Obj):
        raise LeyError("`sheet` needs a character or thing, not a plain value", line)
    return stats_text(g, who)


def b_ask(g, a, k, line):
    if not a or len(a) > 2 or not isinstance(a[0], str):
        raise LeyError("`ask(\"question\")` takes the question to show, and optionally a list of sample answers for automatic players", line)
    samples = DEFAULT_SAMPLES
    if len(a) == 2:
        if not isinstance(a[1], list) or not a[1] or not all(isinstance(x, str) and x for x in a[1]):
            raise LeyError("the second part of `ask` is a list of sample answers (text), for automatic players", line)
        samples = a[1]
    return g.ask_text(a[0], samples, bool(k.get("allow_blank", False)))


def b_ask_number(g, a, k, line):
    if len(a) != 3 or not isinstance(a[0], str) or not all(isinstance(x, int) and not isinstance(x, bool) for x in a[1:]):
        raise LeyError("`ask_number(\"question\", lowest, highest)` takes the question and the two whole numbers the answer must lie between", line)
    q, lo, hi = a
    if lo > hi:
        raise LeyError(f"`ask_number`: the lowest number ({lo}) is above the highest ({hi})", line)
    samples = [str(lo), str((lo + hi) // 2), str(hi)]
    while True:
        text = g.ask_text(q, samples)
        try:
            n = int(text)
        except ValueError:
            n = None
        if n is not None and lo <= n <= hi:
            return n
        g.say(f"  Please type a whole number from {lo} to {hi}.")


def _pronouns_ok(text):
    try:
        parse_pronouns(text, 0)
        return True
    except LeyError:
        return False


def b_choose_pronouns(g, a, k, line):
    if a and isinstance(a[0], str) and len(a) == 1:      # choose_pronouns("question"): the player
        a = [g.instances.get("player"), a[0]]
    if not a:
        a = [g.instances.get("player")]
    if len(a) > 2 or not isinstance(a[0], Obj):
        raise LeyError("`choose_pronouns(who)` takes a character that has a `pronouns` field (or nothing, for the player), "
                       "and optionally the question to show. Without a `player Hero` in the game it needs a character", line)
    who = a[0]
    if "pronouns" not in who.fields:
        raise LeyError(f"`{who}` has no `pronouns` field. Add `pronouns: text = \"they/them\"` to its kind", line)
    g.say(a[1] if len(a) == 2 else "Which pronouns do you use?")
    opts = ["she/her", "he/him", "they/them", "Something else"]
    j = g.choose_option(opts)
    if j < 3:
        val = opts[j]
    else:
        for _ in range(5):
            val = g.ask_text("Type your pronouns as five forms, like xe/xem/xyr/xyrs/xemself (add /plural if they take plural verbs, like \"they are\").",
                             ["xe/xem/xyr/xyrs/xemself"])
            if _pronouns_ok(val):
                break
            g.say("  That is not five forms with / between them. Try again.")
        else:
            raise LeyError("no usable pronouns were typed", line)
    who.fields["pronouns"] = val
    return val



BUILTINS = {
    "ask": b_ask, "choose": b_choose, "sheet": b_sheet, "picked": b_picked, "checkpoint": b_checkpoint, "achievement_points": b_achievement_points, "bar": b_bar, "ln": b_ln, "log": b_log, "next_value": b_next_value, "previous_value": b_previous_value, "restart_game": b_restart_game, "ask_number": b_ask_number, "picked_number": b_picked_number, "choose_pronouns": b_choose_pronouns,
    "who_knows": b_who_knows, "tell": b_tell, "act": b_act, "best_action": b_best_action, "scores": b_scores,
    "achieve": b_achieve, "achieved": b_achieved, "achievements": b_achievements,
    "tick": b_tick, "elapsed": b_elapsed, "every_nth": b_every_nth,
    "count": b_count, "any": b_any, "all": b_all, "none": b_none, "average": b_average, "median": b_median,
    "sorted": b_sorted, "rand": b_rand, "bell": b_bell, "normal": b_normal, "poisson": b_poisson,
    "exponential": b_exponential, "triangle": b_triangle, "rand_low": b_low, "rand_high": b_high,
    "plural": b_plural, "article": b_a, "the": b_the, "join_and": b_join_and, "join_or": b_join_or,
    "words": b_words, "ordinal": b_ordinal, "check": b_check, "check_chance": b_check_chance, "scenes": b_scenes,
    "roll": b_roll, "random_int": b_random_int, "chance": b_chance, "weighted_pick": b_weighted_pick,
    "length": b_length, "min": b_min, "max": b_max, "clamp": b_clamp, "round": b_round,
    "abs": _simple(abs), "floor": _simple(math.floor), "ceil": _simple(math.ceil),
    "sum": b_sum, "sqrt": _simple(math.sqrt), "pow": _simple(pow),
    "upper": _simple(str.upper), "lower": _simple(str.lower), "capitalize": _simple(lambda s: s[:1].upper() + s[1:]),
    "trim": _simple(str.strip), "replace": _simple(lambda s, o, n: s.replace(o, n)),
    "starts_with": _simple(str.startswith), "ends_with": _simple(str.endswith),
    "split": _simple(lambda s, sep=None: s.split(sep)), "join": _simple(lambda xs, sep="": sep.join(xs)),
    "text": lambda g, a, k, line: fmt(a[0]),
    "int": lambda g, a, k, line: _to_number(int, a, line), "double": lambda g, a, k, line: _to_number(float, a, line),
    "related": b_related, "assert": b_assert,
    "type_of": lambda g, a, k, line: ley_type_name(a[0]),
    "set": lambda g, a, k, line: OSet(a[0]) if a else OSet(),
    "stack": lambda g, a, k, line: Stack(), "queue": lambda g, a, k, line: Queue(),
    "deque": lambda g, a, k, line: Deque(), "pqueue": lambda g, a, k, line: PQueue(),
    "counter": lambda g, a, k, line: Counter(),
    "grid": lambda g, a, k, line: Grid(a[0], a[1], a[2]),
}


def _empty(what):
    raise MissingError(f"cannot take from an empty {what}; check `is_empty()` first, or use the `_or(default)` form", 0)


def _take(items, idx, what, default=None, has_default=False):
    if not items:
        if has_default:
            return default
        _empty(what)
    return items.pop(idx)


def _pq_pop(o, default=None, has_default=False):
    if not o.items:
        if has_default:
            return default
        _empty("pqueue")
    best = min(o.items, key=lambda t: (-t[0], t[1]))
    o.items.remove(best)
    return best[2]


def _pq_peek(o):
    if not o.items:
        _empty("pqueue")
    return min(o.items, key=lambda t: (-t[0], t[1]))[2]


def _pq_push(o, v, pr):
    o.n += 1
    o.items.append((pr, o.n, v))


def _most_common(o, n):
    order = {k: i for i, k in enumerate(o.d)}
    return sorted(o.d.items(), key=lambda kv: (-kv[1], order[kv[0]]))[:n]


def _neighbours(o, x, y, diagonals=False):
    ds = [(dx, dy) for dy in (-1, 0, 1) for dx in (-1, 0, 1) if (dx or dy) and (diagonals or not (dx and dy))]
    return [(x + dx, y + dy) for dx, dy in ds if 0 <= x + dx < o.w and 0 <= y + dy < o.h]


def _grid_fill(o, v):
    o.cells = [[v] * o.w for _ in range(o.h)]


def _list_remove(o, v, line):
    if v not in o:
        raise MissingError(f"{fmt(v)} is not in this list, so it cannot be removed", line)
    o.remove(v)


def _index_of(o, v, line):
    if v not in o:
        raise MissingError(f"{fmt(v)} is not in this list", line)
    return o.index(v)


def _pick(g, o, a, k, line):
    items = list(o)
    if not items:
        raise MissingError("cannot pick from an empty collection", line)
    return g.rngs["dice"].choice(items)


def _sort_field(x, name, line):
    if isinstance(x, Obj) and name in x.fields:
        return x.fields[name]
    if isinstance(x, dict) and name in x:
        return x[name]
    raise LeyError(f"`sort(by=\"{name}\")` needs every item to have a field called `{name}`, but {fmt(x)} does not", line)


def _list_sort(g, o, a, k, line):
    by, rev = k.get("by"), k.get("reverse", False)
    if by is not None and not isinstance(by, str):
        raise LeyError("`by=` takes the name of a field as text, for example `xs.sort(by=\"strength\")`", line)
    if not isinstance(rev, bool):
        raise LeyError("`reverse=` is `true` or `false`", line)
    try:
        o.sort(key=None if by is None else (lambda x: _sort_field(x, by, line)), reverse=rev)
    except TypeError:
        raise LeyError("cannot sort these items: they cannot be compared with each other", line) from None


def _dict_remove(o, key, line):
    if key not in o:
        raise MissingError(f"there is no key {fmt(key)} in this map", line)
    return o.pop(key)


LEY_TYPES = {"NoneType": "nothing", "bool": "bool", "int": "int", "float": "double", "Percent": "percent", "str": "text",
             "list": "list", "QList": "list", "tuple": "tuple", "dict": "map", "set": "set", "OSet": "set", "range": "range",
             "Happening": "event", "Relation": "relation", "Stack": "stack", "Queue": "queue", "Deque": "deque",
             "PQueue": "pqueue", "Counter": "counter", "Grid": "grid"}


def ley_type_name(v):
    """The type as Ley names it (`text`, `double`, `map`...); an entity gives its kind and an enum value its enum."""
    if isinstance(v, Obj):
        return v.type
    if isinstance(v, EnumVal):
        return v.enum
    return LEY_TYPES.get(type(v).__name__, type(v).__name__)


def _pop(g, o, a, k, line):
    if not o:
        raise MissingError("cannot take an item from an empty list", line)
    i = a[0] if a else -1
    if not -len(o) <= i < len(o):
        raise MissingError(f"position {fmt(i)} is outside this list (it has {len(o)} items)", line)
    return o.pop(i)


def _dict_get(g, o, a, k, line):
    if a[0] in o:
        return o[a[0]]
    if len(a) > 1:
        return a[1]
    raise MissingError(f"there is no key {fmt(a[0])} in this map; give a fallback with `.get(key, default)` or use `key ?? default`", line)


METHODS = {
    ("list", "append"): lambda g, o, a, k, l: o.append(a[0]),
    ("list", "insert"): lambda g, o, a, k, l: o.insert(a[0], a[1]),
    ("list", "extend"): lambda g, o, a, k, l: o.extend(a[0]),
    ("list", "pop"): _pop,
    ("list", "remove"): lambda g, o, a, k, l: _list_remove(o, a[0], l),
    ("list", "clear"): lambda g, o, a, k, l: o.clear(),
    ("list", "count"): lambda g, o, a, k, l: o.count(a[0]),
    ("list", "index_of"): lambda g, o, a, k, l: _index_of(o, a[0], l),
    ("list", "sort"): _list_sort,
    ("list", "reverse"): lambda g, o, a, k, l: o.reverse(),
    ("list", "shuffle"): lambda g, o, a, k, l: g.rngs["dice"].shuffle(o),
    ("list", "pick"): _pick,
    ("set", "add"): lambda g, o, a, k, l: o.add(a[0]),
    ("set", "remove"): lambda g, o, a, k, l: o.remove(a[0]),
    ("set", "discard"): lambda g, o, a, k, l: o.discard(a[0]),
    ("set", "union"): lambda g, o, a, k, l: o | a[0],
    ("set", "intersect"): lambda g, o, a, k, l: o & a[0],
    ("set", "minus"): lambda g, o, a, k, l: o - a[0],
    ("set", "is_subset"): lambda g, o, a, k, l: o <= a[0],
    ("set", "pick"): _pick,
    ("dict", "get"): _dict_get,
    ("dict", "keys"): lambda g, o, a, k, l: list(o.keys()),
    ("dict", "values"): lambda g, o, a, k, l: list(o.values()),
    ("dict", "items"): lambda g, o, a, k, l: list(o.items()),
    ("dict", "remove"): lambda g, o, a, k, l: _dict_remove(o, a[0], l),
    ("dict", "discard"): lambda g, o, a, k, l: o.pop(a[0], None),
    ("dict", "merge"): lambda g, o, a, k, l: o.update(a[0]),
    ("dict", "clear"): lambda g, o, a, k, l: o.clear(),
    ("Stack", "push"): lambda g, o, a, k, l: o.items.append(a[0]),
    ("Stack", "pop"): lambda g, o, a, k, l: _take(o.items, -1, "stack"),
    ("Stack", "pop_or"): lambda g, o, a, k, l: _take(o.items, -1, "stack", a[0], True),
    ("Stack", "peek"): lambda g, o, a, k, l: o.items[-1] if o.items else _empty("stack"),
    ("Stack", "is_empty"): lambda g, o, a, k, l: not o.items,
    ("Stack", "clear"): lambda g, o, a, k, l: o.items.clear(),
    ("Queue", "enqueue"): lambda g, o, a, k, l: o.items.append(a[0]),
    ("Queue", "dequeue"): lambda g, o, a, k, l: _take(o.items, 0, "queue"),
    ("Queue", "dequeue_or"): lambda g, o, a, k, l: _take(o.items, 0, "queue", a[0], True),
    ("Queue", "peek"): lambda g, o, a, k, l: o.items[0] if o.items else _empty("queue"),
    ("Queue", "is_empty"): lambda g, o, a, k, l: not o.items,
    ("Queue", "clear"): lambda g, o, a, k, l: o.items.clear(),
    ("Deque", "push_front"): lambda g, o, a, k, l: o.items.insert(0, a[0]),
    ("Deque", "push_back"): lambda g, o, a, k, l: o.items.append(a[0]),
    ("Deque", "pop_front"): lambda g, o, a, k, l: _take(o.items, 0, "deque"),
    ("Deque", "pop_back"): lambda g, o, a, k, l: _take(o.items, -1, "deque"),
    ("Deque", "peek_front"): lambda g, o, a, k, l: o.items[0] if o.items else _empty("deque"),
    ("Deque", "peek_back"): lambda g, o, a, k, l: o.items[-1] if o.items else _empty("deque"),
    ("Deque", "is_empty"): lambda g, o, a, k, l: not o.items,
    ("Deque", "clear"): lambda g, o, a, k, l: o.items.clear(),
    ("PQueue", "push"): lambda g, o, a, k, l: _pq_push(o, a[0], a[1]),
    ("PQueue", "pop"): lambda g, o, a, k, l: _pq_pop(o),
    ("PQueue", "pop_or"): lambda g, o, a, k, l: _pq_pop(o, a[0], True),
    ("PQueue", "peek"): lambda g, o, a, k, l: _pq_peek(o),
    ("PQueue", "is_empty"): lambda g, o, a, k, l: not o.items,
    ("PQueue", "clear"): lambda g, o, a, k, l: o.items.clear(),
    ("Counter", "add"): lambda g, o, a, k, l: o.d.__setitem__(a[0], o.d.get(a[0], 0) + (a[1] if len(a) > 1 else 1)),
    ("Counter", "remove"): lambda g, o, a, k, l: o.d.__setitem__(a[0], max(0, o.d.get(a[0], 0) - (a[1] if len(a) > 1 else 1))),
    ("Counter", "count"): lambda g, o, a, k, l: o.d.get(a[0], 0),
    ("Counter", "total"): lambda g, o, a, k, l: sum(o.d.values()),
    ("Counter", "most_common"): lambda g, o, a, k, l: _most_common(o, a[0]),
    ("Grid", "width"): lambda g, o, a, k, l: o.w,
    ("Grid", "height"): lambda g, o, a, k, l: o.h,
    ("Grid", "in_bounds"): lambda g, o, a, k, l: 0 <= a[0] < o.w and 0 <= a[1] < o.h,
    ("Grid", "neighbours"): lambda g, o, a, k, l: _neighbours(o, a[0], a[1], k.get("diagonals", False)),
    ("Grid", "fill"): lambda g, o, a, k, l: _grid_fill(o, a[0]),
    ("str", "upper"): lambda g, o, a, k, l: o.upper(),
    ("str", "lower"): lambda g, o, a, k, l: o.lower(),
}
