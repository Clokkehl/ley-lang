"""Runtime for the Ley reference interpreter: world, rules, director, scenes."""
import difflib
import glob
import os
import random
import tomllib
from collections import defaultdict

from . import ast as A
from .parser import LeyError, parse_source


# ------------------------------------------------------------ signals
class ReturnSignal(Exception):
    def __init__(self, value=None):
        self.value = value


class ContinueSignal(Exception):
    pass


class FinishSignal(Exception):
    pass


# ------------------------------------------------------------ values
class EnumVal:
    def __init__(self, enum, name):
        self.enum, self.name = enum, name

    def __repr__(self):
        return self.name


class Obj:
    """An entity instance or record value."""

    def __init__(self, typ, ident, fields):
        self.type, self.ident, self.fields = typ, ident, fields

    def __repr__(self):
        return str(self.fields.get("name", self.ident or self.type))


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


def fmt(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        return f"{v:.6g}"
    if isinstance(v, (EnumVal,)):
        return v.name
    if isinstance(v, Obj):
        return str(v.fields.get("name", v.ident or v.type))
    if isinstance(v, list):
        return "[" + ", ".join(fmt(x) for x in v) + "]"
    if isinstance(v, tuple):
        return "(" + ", ".join(fmt(x) for x in v) + ")"
    if isinstance(v, set):
        return "{" + ", ".join(fmt(x) for x in v) + "}"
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
        self.allow_force = bool(d.get("project", {}).get("allow_force", d.get("allow_force", False)))


def load_project(path):
    """Return (config, items) for a project directory or a single .ley file."""
    if os.path.isdir(path):
        files = sorted(glob.glob(os.path.join(path, "**", "*.ley"), recursive=True))
        cfg_path = os.path.join(path, "ley.toml")
    else:
        files = [path]
        cfg_path = os.path.join(os.path.dirname(path) or ".", "ley.toml")
    cfg = {}
    if os.path.exists(cfg_path):
        with open(cfg_path, "rb") as f:
            cfg = tomllib.load(f)
    items = []
    for fp in files:
        with open(fp, encoding="utf-8") as f:
            try:
                parsed = parse_source(f.read(), fp)
            except LeyError as e:
                raise LeyError(f"{os.path.relpath(fp)}: {e}".split(": ", 1)[-1], e.line) from None
        for it in parsed:
            if isinstance(it, list):
                items.extend(it)
            else:
                items.append(it)
    return Config(cfg), items


class Frame:
    def __init__(self, locals_=None, self_obj=None):
        self.locals = locals_ or {}
        self.self_obj = self_obj


class Game:
    def __init__(self, config, items, chooser=None, echo=None):
        self.cfg = config
        self.chooser = chooser
        self.echo = echo
        self.out = []
        self.warnings = {}
        self.rngs = {n: random.Random(f"{config.seed}:{n}") for n in ("director", "text", "dice", "player")}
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
        self._build(items)

    # ------------------------------------------------------------ build
    def _build(self, items):
        by = defaultdict(list)
        for it in items:
            by[type(it).__name__].append(it)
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
        for v in by["VarDecl"]:
            self.globals[v.name] = self.eval(v.value, Frame())
        for r in by["RuleDecl"]:
            for tr in r.triggers:
                self.rules.append((r.priority, len(self.rules), tr, None, r.name))
        for s in by["SceneDecl"]:
            if s.name in self.scenes:
                raise LeyError(f"scene `{s.name}` is defined twice", s.line)
            self.scenes[s.name] = s
            self.scene_order.append(s.name)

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
            return fr.self_obj.fields[name]
        if name in self.globals:
            return self.globals[name]
        if name in self.enum_vals:
            return self.enum_vals[name]
        if name in self.instances:
            return self.instances[name]
        if name in self.relations:
            return self.relations[name]
        if name in self.types and self.types[name]["kind"] == "entity":
            return self.instances_of(name)
        if name in self.types or name in self.fns or name in BUILTINS:
            return ("callable", name)
        pool = (list(fr.locals) + list(self.globals) + list(self.enum_vals) + list(self.instances)
                + list(BUILTINS))
        raise LeyError(f"I don't know the name `{name}`; {self._hint(name, pool)}", line)

    def assign_name(self, name, value, fr, line):
        if name in fr.locals:
            fr.locals[name] = value
        elif fr.self_obj is not None and name in fr.self_obj.fields:
            self.set_field(fr.self_obj, name, value, line)
        elif name in self.globals:
            self.globals[name] = value
        else:
            pool = list(fr.locals) + list(self.globals)
            raise LeyError(f"`{name}` has not been created yet, so it cannot be changed here; {self._hint(name, pool)} "
                           f"If it is a new value, create it at the top of a file first, for example `{name} = 0`", line)

    def set_field(self, obj, name, value, line):
        if name not in obj.fields:
            raise LeyError(f"`{obj}` has no field `{name}`; {self._hint(name, obj.fields)}", line)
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

    def e_Pct(self, n, fr):
        return n.v / 100

    def e_PctOf(self, n, fr):
        return self.eval(n.x, fr) * n.v / 100

    def e_Name(self, n, fr):
        return self.lookup(n.id, fr, n.line)

    def e_Attr(self, n, fr):
        o = self.eval(n.obj, fr)
        if isinstance(o, Obj):
            if n.name in o.fields:
                return o.fields[n.name]
            raise LeyError(f"`{o}` has no field `{n.name}`; {self._hint(n.name, o.fields)}", n.line)
        raise LeyError(f"cannot read `.{n.name}` from {type(o).__name__}", n.line)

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
            raise LeyError(f"there is no key {fmt(k)} in this map; keys are {fmt(list(o))}", n.line) from None
        except IndexError:
            raise LeyError(f"position {fmt(k)} is outside this list (it has {len(o)} items)", n.line) from None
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
        return set(self.eval(x, fr) for x in n.items)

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

    def call_fn(self, fn, pos, named, fr, line, depth=[0]):
        names = [p.name for p in fn.params]
        if len(pos) > len(names):
            raise LeyError(f"`{fn.name}` takes {len(names)} values but was given {len(pos)}", line)
        for nm, v in zip(names, pos):
            fr.locals[nm] = v
        for nm, v in named.items():
            if nm not in names:
                raise LeyError(f"`{fn.name}` has no parameter `{nm}`; {self._hint(nm, names)}", line)
            fr.locals[nm] = v
        missing = [x for x in names if x not in fr.locals]
        if missing:
            raise LeyError(f"`{fn.name}` needs a value for `{missing[0]}`", line)
        depth[0] += 1
        if depth[0] > 200:
            depth[0] = 0
            raise LeyError(f"`{fn.name}` calls itself too deeply", line)
        try:
            self.exec_block(fn.body, fr)
        except ReturnSignal as r:
            return r.value
        finally:
            depth[0] = max(0, depth[0] - 1)
        return None

    def method(self, o, name, pos, named, line):
        try:
            return METHODS[(type(o).__name__, name)](self, o, pos, named, line)
        except KeyError:
            pass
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
            getattr(self, "x_" + type(s).__name__)(s, fr)

    def x_Narrate(self, s, fr):
        self.say(self.render(s.text, fr))

    def x_ExprStmt(self, s, fr):
        self.eval(s.expr, fr)

    def x_Assign(self, s, fr):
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
            cur = self.eval(t, fr)
            if isinstance(s.value, A.Pct) and s.op in ("+=", "-="):
                # `x -= 10%` means 10% of the current value; `x -= 10` is a flat amount
                v = cur * (1 + v if s.op == "+=" else 1 - v)
            else:
                v = self.binop(s.op[0], cur, v, s.line)
            if isinstance(cur, int) and not isinstance(cur, bool) and isinstance(v, float):
                v = int(math.floor(v + 0.5)) if v >= 0 else -int(math.floor(-v + 0.5))
        self.store(t, v, fr, s.line)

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
        it = self.eval(s.iter, fr)
        if isinstance(it, dict):
            it = list(it.items())
        elif isinstance(it, set):
            it = sorted(it, key=lambda x: fmt(x))
        for item in list(it):
            if len(s.names) == 1:
                fr.locals[s.names[0]] = item
            else:
                if len(item) != len(s.names):
                    raise LeyError(f"cannot unpack {len(item)} values into {len(s.names)} names", s.line)
                for nm, v in zip(s.names, item):
                    fr.locals[nm] = v
            self.exec_block(s.body, fr)

    def x_Match(self, s, fr):
        v = self.eval(s.subject, fr)
        for exprs, body in s.arms:
            if any(self.eval(e, fr) == v for e in exprs):
                return self.exec_block(body, fr)
        self.exec_block(s.orelse, fr)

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
        self.queue.append((s.name, [self.eval(a, fr) for _, a in s.args]))

    in_call = False
    hints = []

    def x_CallScene(self, s, fr):
        if s.name not in self.scenes:
            raise LeyError(f"no scene called `{s.name}`; {self._hint(s.name, self.scenes)}", s.line)
        args = [(nm, self.eval(a, fr)) for nm, a in s.args]
        prev, self.in_call = self.in_call, True
        try:
            self.run_scene(self.scenes[s.name], args, s.line)
        finally:
            self.in_call = prev

    def x_Hub(self, s, fr):
        for _ in range(500):
            avail = [o for o in s.options if o.guard is None or self.eval(o.guard, fr)]
            if not avail:
                raise LeyError("every option of this hub is switched off by its `if`, so the player is stuck", s.line)
            texts = [self.render(o.text, fr) for o in avail]
            self.hints = [self.render(o.hint, fr) if o.hint else None for o in avail]
            k = self.choose_option(texts)
            self.exec_block(avail[k].body, fr)
        raise LeyError("this hub has been shown 500 times in a row; is there an option that ends it with `return`?", s.line)

    def choose_option(self, texts):
        if self.chooser is None:
            k = self.rngs["player"].randrange(len(texts))
        else:
            k = self.chooser(texts, self)
        self.say("  > " + texts[k])
        return k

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
        for nm in names:
            if nm not in fr.locals:
                raise LeyError(f"scene `{scene.name}` needs a value for `{nm}`", line)
        if scene.takes is None:
            if not self.in_call:
                self.cost += 1          # only scenes the director picks cost a tick by default
        else:
            self.cost += scene.takes[0] * self.unit_ticks_line(scene.takes[1], scene.line)
        self.played.add(scene.name)
        self.visits[scene.name] += 1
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
            for tr in self.types[obj.type]["triggers"]:
                entries.append((0, seq, tr, obj, obj.type))
                seq += 1
        entries.sort(key=lambda e: (-e[0], e[1]))
        for _, _, tr, obj, name in entries:
            if tr.kind != "every":
                continue
            period = tr.count * self.unit_ticks_line(tr.unit, tr.line)
            if self.tick_no % period:
                continue
            self.run_trigger(tr, obj, {})
            self.process_events()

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
                for tr in self.types[obj.type]["triggers"]:
                    entries.append((0, seq, tr, obj))
                    seq += 1
            entries.sort(key=lambda e: (-e[0], e[1]))
            for _, _, tr, obj in entries:
                if tr.kind == "on" and tr.event == name:
                    bound = dict(zip(tr.event_params, args))
                    self.run_trigger(tr, obj, bound)

    def candidates(self):
        best, out = None, []
        fr = Frame()
        for name in self.scene_order:
            sc = self.scenes[name]
            if sc.when is None or (sc.once and name in self.played):
                continue
            if sc.params:
                continue
            if self.eval(sc.when, fr):
                if best is None or sc.priority > best:
                    best, out = sc.priority, [sc]
                elif sc.priority == best:
                    out.append(sc)
        return out

    def choose_scene(self):
        if self.forced:
            name, args = self.forced
            self.forced = None
            return self.scenes[name], args
        c = self.candidates()
        if not c:
            return None, []
        return (c[0] if len(c) == 1 else self.rngs["director"].choice(c)), []

    def step(self):
        """Play one scene chosen by the director. Returns False when the game cannot go on."""
        sc, args = self.choose_scene()
        if sc is None:
            self.stop = "stuck"
            return False
        self.scene_count += 1
        self.cost = 0
        self.say(f"--- {sc.name} (tick {self.tick_no}) ---")
        marker = len(self.out)
        try:
            if not self.run_scene(sc, [(None, a) for a in args], sc.line):
                self.warn("F007", f"scene `{sc.name}` ran to its end with no hub, `continue`, `return` or `finish_game`; treated as `continue`")
        except ContinueSignal:
            pass
        except FinishSignal:
            pass
        self.process_events()
        return True

    def run(self, max_scenes=2000):
        first = True
        self.process_events()
        while not self.finished:
            if self.scene_count >= max_scenes:
                self.stop = "runaway"
                break
            if not first:
                for _ in range(max(self.cost, 0)):
                    self.tick_no += 1
                    self.run_tick_rules()
            first = False
            if not self.step():
                break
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
    return g.tick_no % a[0] == 0


def b_roll(g, a, k, line):
    if len(a) != 2 or a[0] < 1 or a[1] < 1:
        raise LeyError("`roll(count, sides)` needs two whole numbers of at least 1", line)
    return sum(g.rngs["dice"].randint(1, a[1]) for _ in range(a[0]))


def b_random_int(g, a, k, line):
    if a[0] > a[1]:
        raise LeyError("`random_int(low, high)` needs low to be at most high", line)
    return g.rngs["dice"].randint(a[0], a[1])


def b_chance(g, a, k, line):
    return g.rngs["dice"].random() < a[0]


def b_weighted_pick(g, a, k, line):
    keys = list(a[0])
    return g.rngs["dice"].choices(keys, weights=[a[0][x] for x in keys])[0]


def b_length(g, a, k, line):
    return len(a[0])


def b_min(g, a, k, line):
    return min(a[0]) if len(a) == 1 else min(a)


def b_max(g, a, k, line):
    return max(a[0]) if len(a) == 1 else max(a)


def b_clamp(g, a, k, line):
    return max(a[1], min(a[2], a[0]))


def b_round(g, a, k, line):
    import math
    return int(math.floor(a[0] + 0.5))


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


import math  # noqa: E402

BUILTINS = {
    "tick": b_tick, "elapsed": b_elapsed, "every_nth": b_every_nth,
    "roll": b_roll, "random_int": b_random_int, "chance": b_chance, "weighted_pick": b_weighted_pick,
    "length": b_length, "min": b_min, "max": b_max, "clamp": b_clamp, "round": b_round,
    "abs": _simple(abs), "floor": _simple(math.floor), "ceil": _simple(math.ceil),
    "sum": _simple(lambda x: sum(x)), "sqrt": _simple(math.sqrt), "pow": _simple(pow),
    "upper": _simple(str.upper), "lower": _simple(str.lower), "capitalize": _simple(lambda s: s[:1].upper() + s[1:]),
    "trim": _simple(str.strip), "replace": _simple(lambda s, o, n: s.replace(o, n)),
    "starts_with": _simple(str.startswith), "ends_with": _simple(str.endswith),
    "split": _simple(lambda s, sep=None: s.split(sep)), "join": _simple(lambda xs, sep="": sep.join(xs)),
    "text": lambda g, a, k, line: fmt(a[0]),
    "int": lambda g, a, k, line: int(a[0]), "double": lambda g, a, k, line: float(a[0]),
    "related": b_related, "assert": b_assert,
    "type_of": lambda g, a, k, line: type(a[0]).__name__,
}


def _pick(g, o, a, k, line):
    items = o if isinstance(o, list) else sorted(o, key=fmt)
    if not items:
        raise LeyError("cannot pick from an empty collection", line)
    return g.rngs["dice"].choice(items)


def _pop(g, o, a, k, line):
    if not o:
        raise LeyError("cannot take an item from an empty list", line)
    return o.pop(a[0] if a else -1)


METHODS = {
    ("list", "append"): lambda g, o, a, k, l: o.append(a[0]),
    ("list", "insert"): lambda g, o, a, k, l: o.insert(a[0], a[1]),
    ("list", "extend"): lambda g, o, a, k, l: o.extend(a[0]),
    ("list", "pop"): _pop,
    ("list", "remove"): lambda g, o, a, k, l: o.remove(a[0]),
    ("list", "clear"): lambda g, o, a, k, l: o.clear(),
    ("list", "count"): lambda g, o, a, k, l: o.count(a[0]),
    ("list", "index_of"): lambda g, o, a, k, l: o.index(a[0]),
    ("list", "sort"): lambda g, o, a, k, l: o.sort(),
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
    ("dict", "get"): lambda g, o, a, k, l: o.get(a[0], a[1] if len(a) > 1 else None),
    ("dict", "keys"): lambda g, o, a, k, l: list(o.keys()),
    ("dict", "values"): lambda g, o, a, k, l: list(o.values()),
    ("dict", "items"): lambda g, o, a, k, l: list(o.items()),
    ("dict", "remove"): lambda g, o, a, k, l: o.pop(a[0]),
    ("dict", "discard"): lambda g, o, a, k, l: o.pop(a[0], None),
    ("dict", "merge"): lambda g, o, a, k, l: o.update(a[0]),
    ("dict", "clear"): lambda g, o, a, k, l: o.clear(),
    ("str", "upper"): lambda g, o, a, k, l: o.upper(),
    ("str", "lower"): lambda g, o, a, k, l: o.lower(),
}
