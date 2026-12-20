"""`ley format` and `ley fix`.

format: layout only. It never changes what a program means, and it checks that: the token stream before and after
must be identical, otherwise nothing is written.
  - no trailing spaces, no blank lines at the start or end, exactly one newline at the end of the file
  - never more than one blank line in a row
  - exactly one blank line before each top-level declaration (a comment block right above it counts as part of it)
  - top-level `name = value` lines stay together, as written

fix: applies the suggestions the linter can do by itself, one rewrite at a time, and re-checks each result.
  S001  `for each x in xs` + `if c`      ->  `for each x in xs where c`
  S003  `if c` / `x = a` / `else` / `x = b`  ->  `x = a if c else b`
  S004  `if not c`                        ->  `unless c`
Nothing is changed unless the rewritten file still parses. S002 (counting loops) needs a person to choose the wording.
"""
import os
import re

from check_grammar import LeyError, tokenize

DECL = re.compile(r"^(scene|rule|entity|fn|event|enum|trait|record|relation|modifier|whenever|grammar)\b")
INST = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*\s+[A-Za-z_][A-Za-z0-9_]*\s*(#.*)?$")


def tokens(src):
    return [(t[0], t[1]) if isinstance(t, tuple) else (t.kind, t.val) for t in tokenize(src)]


def format_text(src):
    lines = [l.rstrip() for l in src.replace("\r\n", "\n").split("\n")]
    out = []
    for l in lines:
        if not l and (not out or not out[-1]):
            continue                       # no leading blanks, never two blanks in a row
        out.append(l)
    while out and not out[-1]:
        out.pop()
    # one blank line before each top-level declaration (keeping its comment block attached)
    res = []
    for i, l in enumerate(out):
        res.append(l)
    final = []
    i = 0
    n = len(res)
    starts = set()
    for i, l in enumerate(res):
        if DECL.match(l) or (INST.match(l) and i + 1 < n and res[i + 1].startswith("  ")):
            b = i
            while b > 0 and res[b - 1].startswith("#"):
                b -= 1
            starts.add(b)
    for i, l in enumerate(res):
        if i in starts and final and final[-1] != "":
            final.append("")
        final.append(l)
    new = "\n".join(final) + "\n"
    if tokens(new) != tokens(src.rstrip() + "\n" if src.strip() else src):
        raise LeyError("formatting would change the meaning of this file, so it was left alone (this is a bug in `ley format`)", 0)
    return new


# ------------------------------------------------------------------ fix
def indent_of(l):
    return len(l) - len(l.lstrip(" "))


def split_comment(line):
    """(code, comment) where comment is a trailing `# ...` that is not inside quoted text."""
    k = line.rfind("#")
    if k >= 0 and '"' not in line[k:]:
        return line[:k].rstrip(), line[k:]
    return line, ""


def fix_text(src, warnings):
    """warnings: lints for this file as dicts with code and line. Returns (new text, list of fixed (code, line))."""
    lines = src.split("\n")
    fixed = []
    for w in sorted(warnings, key=lambda w: -w["line"]):          # bottom up, so line numbers stay valid
        i, code = w["line"] - 1, w["code"]
        if i < 0 or i >= len(lines):
            continue
        l = lines[i]
        ind = indent_of(l)
        if code == "S004" and l.strip().startswith("if not "):
            lines[i] = " " * ind + "unless " + l.strip()[len("if not "):]
            fixed.append((code, w["line"]))
        elif code == "S003" and i + 3 < len(lines):
            parts = [split_comment(x.strip()) for x in lines[i:i + 4]]
            (c, cc), (a, ca), (e, ce), (b, cb) = parts
            note = " ".join(x for x in (cc, ca, ce, cb) if x)
            if (c.startswith("if ") and e == "else" and indent_of(lines[i + 1]) == ind + 2 and indent_of(lines[i + 3]) == ind + 2
                    and indent_of(lines[i + 2]) == ind and " = " in a and " = " in b):
                ta, va = a.split(" = ", 1)
                tb, vb = b.split(" = ", 1)
                if ta == tb:
                    lines[i:i + 4] = [" " * ind + f"{ta} = {va} if {c[3:]} else {vb}" + (("   " + note) if note else "")]
                    fixed.append((code, w["line"]))
        elif code == "S001" and l.strip().startswith("for each ") and " where " not in l and i + 1 < len(lines):
            nxt = lines[i + 1]
            lc, lcom = split_comment(l)
            nc, ncom = split_comment(nxt)
            if nc.strip().startswith("if ") and indent_of(nxt) == ind + 2:
                j = i + 2
                while j < len(lines) and (not lines[j].strip() or indent_of(lines[j]) >= ind + 4):
                    j += 1
                body = lines[i + 2:j]
                if body and not (j < len(lines) and lines[j].strip().startswith("else") and indent_of(lines[j]) == ind + 2):
                    note = " ".join(x for x in (lcom, ncom) if x)
                    head = lc + " where " + nc.strip()[3:] + (("   " + note) if note else "")
                    lines[i:j] = [head] + [x[2:] if x.strip() else x for x in body]
                    fixed.append((code, w["line"]))
    return "\n".join(lines), fixed


def project_files(path):
    if os.path.isfile(path):
        return [path]
    out = []
    libs = os.path.abspath(os.path.join(path, "libs"))
    for root, _d, fs in os.walk(path):
        for f in sorted(fs):
            fp = os.path.join(root, f)
            if f.endswith(".ley") and not os.path.abspath(fp).startswith(libs + os.sep):
                out.append(fp)
    return sorted(out)
