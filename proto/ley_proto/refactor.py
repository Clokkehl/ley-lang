"""Project-wide views and edits for tools and editors: `ley symbols` (every global variable, with where it is used)
and `ley rename` (change one name everywhere, safely).

The rename works on the text of the .ley files, one line at a time. A name is changed in code, and inside the `{ ... }`
of quoted text, but never inside the plain words of a text, never in a `#` comment, and never after a `.` (that is a
field of something else). It refuses when the name is also used for something else (a field, a loop name, a `let`,
a parameter, a scene) because it could not tell which one you mean. After the edit the project is read again; if it
no longer loads, nothing is written."""
import glob
import json
import os
import re

from .interp import load_project
from . import ast as A

NAME_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*$")
DECL_RE = re.compile(r"^([A-Za-z_][A-Za-z0-9_]*)\s*(?::\s*([^=]+?))?\s*=\s*(.+?)\s*$")
SCENE_RE = re.compile(r"^(?:scene|sequence)\s+([A-Za-z_][A-Za-z0-9_.]*)")
KEYWORDS_AT_TOP = {"scene", "sequence", "entity", "trait", "rule", "fn", "enum", "event", "grammar", "relation", "import",
                   "record", "player", "modifier", "every", "on", "when", "once", "let"}


class RefactorError(Exception):
    pass


def project_files(path):
    if os.path.isdir(path):
        libdir = os.path.join(os.path.abspath(path), "libs") + os.sep
        gen = os.path.join(os.path.abspath(path), "generated") + os.sep
        return sorted(f for f in glob.glob(os.path.join(path, "**", "*.ley"), recursive=True)
                      if not os.path.abspath(f).startswith(libdir) and not os.path.abspath(f).startswith(gen))
    return [path]


def split_line(line):
    """Cut a source line into (kind, text) pieces: `code`, `text` (a quoted string, with its quotes) or `comment`."""
    out, i, n, code = [], 0, len(line), []
    while i < n:
        c = line[i]
        if c == "#":
            if code:
                out.append(("code", "".join(code)))
            out.append(("comment", line[i:]))
            return out
        if c == '"':
            j = i + 1
            while j < n:
                if line[j] == "\\":
                    j += 2
                    continue
                if line[j] == '"':
                    break
                j += 1
            if code:
                out.append(("code", "".join(code)))
                code = []
            out.append(("text", line[i:j + 1]))
            i = j + 1
            continue
        code.append(c)
        i += 1
    if code:
        out.append(("code", "".join(code)))
    return out


def braces(text):
    """The (start, end) of each top-level `{ ... }` inside a quoted text."""
    spans, depth, start, i, n = [], 0, 0, 0, len(text)
    while i < n:
        c = text[i]
        if c == "\\":
            i += 2
            continue
        if c == "{":
            if depth == 0:
                start = i
            depth += 1
        elif c == "}" and depth:
            depth -= 1
            if depth == 0:
                spans.append((start, i + 1))
        i += 1
    return spans


def name_pattern(name):
    return re.compile(r"(?<![A-Za-z0-9_.])" + re.escape(name) + r"(?![A-Za-z0-9_])")


def sub_code(code, pat, new):
    return pat.sub(new, code)


def sub_text(text, pat, new):
    """Inside a quoted text, change the name only within `{ ... }`, and not inside quotes nested there."""
    out, last = [], 0
    for s, e in braces(text):
        out.append(text[last:s])
        inner = text[s:e]
        pieces = []
        for kind, seg in split_line(inner):
            pieces.append(sub_text(seg, pat, new) if kind == "text" else seg if kind == "comment" else sub_code(seg, pat, new))
        out.append("".join(pieces))
        last = e
    out.append(text[last:])
    return "".join(out)


def rename_line(line, pat, new):
    out = []
    for kind, seg in split_line(line):
        if kind == "code":
            out.append(sub_code(seg, pat, new))
        elif kind == "text":
            out.append(sub_text(seg, pat, new))
        else:
            out.append(seg)
    return "".join(out)


def count_line(line, pat):
    n = 0
    for kind, seg in split_line(line):
        if kind == "code":
            n += len(pat.findall(seg))
        elif kind == "text":
            for s, e in braces(seg):
                for k2, s2 in split_line(seg[s:e]):
                    if k2 == "code":
                        n += len(pat.findall(s2))
    return n


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read().split("\n")


def global_declarations(path):
    """Every top-level variable written as `name = value` or `name: type = value`, in file order."""
    found = []
    for fp in project_files(path):
        for ln, line in enumerate(read(fp), 1):
            if not line or line[0] in " \t#":
                continue
            m = DECL_RE.match(line)
            if not m:
                continue
            first = line.split()[0]
            if first in KEYWORDS_AT_TOP or first.rstrip(":") in KEYWORDS_AT_TOP:
                continue
            if "." in m.group(1):
                continue
            found.append({"name": m.group(1), "type": (m.group(2) or "").strip(), "value": m.group(3), "file": fp, "line": ln})
    return found


def other_uses(path, name):
    """Things other than a global that also carry this name: fields, scenes, functions, `let` and loop names, parameters."""
    reasons = []
    cfg, items = load_project(path)
    for it in items:
        k = type(it).__name__
        if k in ("EntityDecl", "TraitDecl", "RecordDecl"):
            for f in it.fields:
                if f.name == name:
                    reasons.append(f"a field of `{it.name}`")
            if k == "EntityDecl" and it.name == name:
                reasons.append("a kind of character")
        elif k in ("SceneDecl", "FnDecl", "EventDecl", "EnumDecl", "RuleDecl"):
            if it.name == name:
                reasons.append(f"a {k[:-4].lower()}")
            for p in getattr(it, "params", []) or []:
                if getattr(p, "name", p) == name:
                    reasons.append(f"a parameter of `{it.name}`")
        elif k == "InstanceDecl" and getattr(it, "name", None) == name:
            reasons.append("a character or thing")
    pat_let = re.compile(r"^\s*(?:let\s+" + re.escape(name) + r"\b|for\s+each\s+(?:[A-Za-z_][A-Za-z0-9_]*\s*,\s*)*" + re.escape(name) + r"\b)")
    for fp in project_files(path):
        for ln, line in enumerate(read(fp), 1):
            if pat_let.match(line):
                reasons.append(f"a `let` or loop name at {os.path.basename(fp)}:{ln}")
    return sorted(set(reasons))


def symbols(path):
    """A table of every global variable: where it is declared, its type, how often it is read and changed, and warnings."""
    cfg, items = load_project(path)
    decls = global_declarations(path)
    known = {v.name for v in items if type(v).__name__ == "VarDecl"}
    decls = [d for d in decls if d["name"] in known]
    write_re = lambda nm: re.compile(r"^\s*" + re.escape(nm) + r"\s*(?:[-+*/]?=(?!=)|\s+(?:gains|loses)\b)")
    rows = []
    for d in decls:
        nm = d["name"]
        pat = name_pattern(nm)
        wre = write_re(nm)
        uses = writes = 0
        scenes = set()
        for fp in project_files(path):
            scene = None
            for ln, line in enumerate(read(fp), 1):
                m = SCENE_RE.match(line)
                if m:
                    scene = m.group(1)
                elif line and line[0] not in " \t#" and not line.startswith(("fn ", "rule ", "entity ", "every ")):
                    scene = scene if line.startswith(" ") else scene
                if fp == d["file"] and ln == d["line"]:
                    continue
                c = count_line(line, pat)
                if c:
                    if wre.match(line):
                        writes += 1
                        uses += c - 1
                    else:
                        uses += c
                    if scene:
                        scenes.add(scene)
        warnings = []
        if uses + writes == 0:
            warnings.append("never used")
        elif uses == 0:
            warnings.append("never read (only changed)")
        elif writes == 0:
            warnings.append("never changed (could be a fixed value)")
        if len(scenes) == 1 and uses + writes > 0:
            warnings.append("used in one scene only (could be a `let`)")
        rows.append({"name": nm, "type": d["type"] or "(worked out)", "value": d["value"], "file": os.path.relpath(d["file"], path if os.path.isdir(path) else os.path.dirname(path) or "."),
                     "line": d["line"], "reads": uses, "changes": writes, "scenes": sorted(scenes), "warnings": warnings})
    return rows


def symbols_text(rows):
    if not rows:
        return "(no global variables)"
    w = max(len(r["name"]) for r in rows)
    out = [f"{'name':<{w}}  {'type':<14} {'value':<14} {'reads':>5} {'changes':>7}  where"]
    for r in rows:
        extra = ("  !! " + "; ".join(r["warnings"])) if r["warnings"] else ""
        out.append(f"{r['name']:<{w}}  {r['type']:<14.14} {r['value']:<14.14} {r['reads']:>5} {r['changes']:>7}  {r['file']}:{r['line']}{extra}")
    return "\n".join(out)


def rename(path, old, new, apply=False):
    """Plan (and with `apply`, make) a rename of the global variable `old`. Returns the list of changes."""
    if not NAME_RE.match(new or ""):
        raise RefactorError(f"`{new}` is not a name: use letters, digits and `_`, starting with a letter")
    if old == new:
        raise RefactorError("the old and the new name are the same")
    from .interp import BUILTINS
    from .parser import RESERVED
    if new in RESERVED or new in BUILTINS:
        raise RefactorError(f"`{new}` is already a word of the language, so it cannot be a name. Pick another, for example `my_{new}`")
    names = {d["name"] for d in global_declarations(path)}
    if old not in names:
        raise RefactorError(f"there is no global variable called `{old}`" + (f"; did you mean `{_close(old, names)}`?" if _close(old, names) else ""))
    if new in names:
        raise RefactorError(f"`{new}` is already a global variable; pick a name that is free")
    clash = other_uses(path, new)
    if clash:
        raise RefactorError(f"`{new}` is already used as {', '.join(clash)}; pick a name that is free")
    amb = other_uses(path, old)
    if amb:
        raise RefactorError(f"`{old}` is also {', '.join(amb)}, so I cannot tell which one you mean. Rename the others first, or pick a different variable")
    pat = name_pattern(old)
    changes, new_files = [], {}
    for fp in project_files(path):
        lines = read(fp)
        out = []
        for ln, line in enumerate(lines, 1):
            nl = rename_line(line, pat, new)
            if nl != line:
                changes.append({"file": os.path.relpath(fp, path if os.path.isdir(path) else os.path.dirname(path) or "."), "path": os.path.abspath(fp), "line": ln, "before": line.strip(), "after": nl.strip(), "old_line": line, "new_line": nl})
            out.append(nl)
        if out != lines:
            new_files[fp] = "\n".join(out)
    if apply and new_files:
        old_text = {fp: "\n".join(read(fp)) for fp in new_files}
        for fp, text in new_files.items():
            with open(fp, "w", encoding="utf-8") as f:
                f.write(text)
        try:
            load_project(path)
        except Exception as e:
            for fp, text in old_text.items():
                with open(fp, "w", encoding="utf-8") as f:
                    f.write(text)
            raise RefactorError(f"the project would not load after the rename, so nothing was changed: {e}")
    return changes


def _close(word, pool):
    import difflib
    m = difflib.get_close_matches(word, sorted(pool), 1, 0.6)
    return m[0] if m else None


def run_symbols(path, as_json):
    rows = symbols(path)
    print(json.dumps({"variables": rows}, indent=2) if as_json else symbols_text(rows))
    return 0


def run_rename(path, old, new, dry, as_json):
    try:
        changes = rename(path, old, new, apply=not dry)
    except RefactorError as e:
        if as_json:
            print(json.dumps({"error": str(e)}))
        else:
            print(f"error: {e}")
        return 2
    if as_json:
        print(json.dumps({"renamed": not dry, "changes": changes}, indent=2))
    else:
        for c in changes:
            print(f"{c['file']}:{c['line']}: {c['before']}  ->  {c['after']}")
        print(f"\n{len(changes)} lines {'would change' if dry else 'changed'}.")
    return 0
