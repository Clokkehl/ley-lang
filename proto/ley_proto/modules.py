"""`import`: bring a library file into a project under an alias.

    import combat as fight        # reads libs/combat.ley
    fight.attack(guard)           # a function from that file
    fight.damage                  # a variable from that file

A library lives in the project's `libs/` folder (`import a.b` reads `libs/a/b.ley`). Every top-level name it
declares (scenes, events, rules, functions, variables, enums and their values, entities, traits, records, relations,
instances) is renamed to `alias.name`, in the library and in the code that uses it, so a library can never clash
with the game or with another library. A library's own names for parameters and loop variables must differ from its
top-level names (the error says which to rename).
"""
import dataclasses
import os

from check_grammar import LeyError
from . import ast as A

# which string fields of which node refer to a top-level name
STR_FIELDS = {
    "Name": ["id"], "CallScene": ["name"], "Fire": ["name"], "Force": ["name"], "TypeRef": ["name"],
    "EnumDecl": ["name"], "GrammarDecl": ["name"], "VarDecl": ["name"], "FnDecl": ["name"], "TraitDecl": ["name"], "RecordDecl": ["name"],
    "EventDecl": ["name"], "RuleDecl": ["name"], "ModifierDecl": ["name"], "RelationDecl": ["name", "a", "b"],
    "EntityDecl": ["name", "parent"], "InstanceDecl": ["type", "name"],
    "SceneDecl": ["name", "sequence", "on_event"], "Trigger": ["event", "rule"],
}
LIST_FIELDS = {"EnumDecl": ["values"], "EntityDecl": ["traits"], "TraitDecl": ["requires"]}
LOCALS = {"Param": ["name"], "ForEach": ["names"], "Query": ["var"], "ListComp": ["var"]}


def exports(items):
    out = set()
    for it in items:
        k = type(it).__name__
        if k in ("EnumDecl", "GrammarDecl", "VarDecl", "FnDecl", "TraitDecl", "RecordDecl", "EventDecl", "RuleDecl", "ModifierDecl",
                 "RelationDecl", "EntityDecl", "SceneDecl", "InstanceDecl"):
            out.add(it.name)
        if k == "EnumDecl":
            out.update(it.values)
    return out


def _walk(node, fn):
    """Call fn on every dataclass node, children first replaced by fn's result."""
    if dataclasses.is_dataclass(node) and not isinstance(node, type):
        for f in dataclasses.fields(node):
            v = getattr(node, f.name)
            setattr(node, f.name, _walk(v, fn))
        return fn(node)
    if isinstance(node, list):
        return [_walk(x, fn) for x in node]
    if isinstance(node, tuple):
        return tuple(_walk(x, fn) for x in node)
    return node


def _check_locals(items, names, lib):
    def look(n):
        k = type(n).__name__
        for fld in LOCALS.get(k, []):
            v = getattr(n, fld)
            for nm in (v if isinstance(v, list) else [v]):
                if nm in names:
                    raise LeyError(f"in library `{lib}`: `{nm}` is both a top-level name and a parameter or loop variable; "
                                   f"rename one of them", getattr(n, "line", 0))
        return n
    for it in items:
        _walk(it, look)


def prefix_items(items, alias, lib):
    names = exports(items)
    _check_locals(items, names, lib)

    def ren(n):
        k = type(n).__name__
        for fld in STR_FIELDS.get(k, []):
            v = getattr(n, fld, None)
            if v in names:
                setattr(n, fld, f"{alias}.{v}")
        for fld in LIST_FIELDS.get(k, []):
            setattr(n, fld, [f"{alias}.{x}" if x in names else x for x in getattr(n, fld)])
        return n
    return [_walk(it, ren) for it in items], {f"{alias}.{x}" for x in names}


def rewrite_uses(items, tables):
    """Turn `alias.x` (attribute access on an import alias) into the one name `alias.x`."""
    def use(n):
        if isinstance(n, A.Attr) and isinstance(n.obj, A.Name) and n.obj.id in tables:
            full = f"{n.obj.id}.{n.name}"
            if full in tables[n.obj.id]:
                return A.Name(full, n.line)
            raise LeyError(f"library `{n.obj.id}` has nothing called `{n.name}`", n.line)
        return n
    return [_walk(it, use) for it in items]


def find_library(root, path):
    rel = path.replace(".", os.sep)
    for cand in (os.path.join(root, "libs", rel + ".ley"), os.path.join(root, "libs", rel, "main.ley")):
        if os.path.isfile(cand):
            return cand
    raise LeyError(f"cannot find library `{path}`; put it in `libs/{rel}.ley` in the project folder", 0)


def resolve_imports(items, root, parse, stack=()):
    """Replace every ImportDecl in `items` by the prefixed contents of its library."""
    imports = [i for i in items if isinstance(i, A.ImportDecl)]
    rest = [i for i in items if not isinstance(i, A.ImportDecl)]
    tables, extra, seen = {}, [], set()
    for imp in imports:
        alias = imp.alias or imp.path.split(".")[-1]
        if alias in seen:
            raise LeyError(f"the import name `{alias}` is used twice", imp.line)
        seen.add(alias)
        fp = find_library(root, imp.path)
        if fp in stack:
            raise LeyError(f"library `{imp.path}` imports itself (directly or through another library)", imp.line)
        with open(fp, encoding="utf-8") as f:
            parsed = parse(f.read(), fp)
        flat = []
        for it in parsed:
            flat.extend(it if isinstance(it, list) else [it])
        flat = resolve_imports(flat, root, parse, stack + (fp,))
        pre, names = prefix_items(flat, alias, imp.path)
        tables[alias] = names
        extra.extend(pre)
    if tables:
        rest = rewrite_uses(rest, tables)
        extra = rewrite_uses(extra, tables) if False else extra
    return extra + rest
