"""Parser: Ley source text -> syntax tree (see ast.py).

The token rules and error messages come from tools/check_grammar.py, so the
two parsers always agree about layout, names and text.
"""
import os
import sys

_TOOLS = os.path.join(os.path.dirname(__file__), "..", "..", "tools")
if _TOOLS not in sys.path:
    sys.path.insert(0, _TOOLS)

from check_grammar import (  # noqa: E402
    LeyError, MissingError, RESERVED, lex_line, scan_string, split_top, tokenize,
)
from . import ast as A  # noqa: E402

_site = [0]


def new_site():
    _site[0] += 1
    return _site[0]


ESCAPES = {"n": "\n", '"': '"', "\\": "\\", "{": "{", "}": "}", "|": "|"}


# ----------------------------------------------------------------- text
def parse_expr_str(s, line):
    toks, _ = lex_line(s.strip(), line, 0)
    toks = [(k, v, line) for k, v, _ in toks] + [("NEWLINE", "", line), ("EOF", "", line)]
    p = Parser(toks)
    e = p.expr()
    if p.kind() != "NEWLINE":
        raise LeyError(f"unexpected {p.describe()} inside {{ }}", line)
    return e


def parse_parts(s, line):
    parts, lit, i = [], [], 0
    while i < len(s):
        c = s[i]
        if c == "\\":
            if s[i + 1:i + 2] not in ESCAPES:
                raise LeyError(f"unknown escape `\\{s[i + 1:i + 2]}`", line)
            lit.append(ESCAPES[s[i + 1:i + 2]])
            i += 2
        elif c == "{":
            depth, j = 1, i + 1
            while j < len(s) and depth:
                if s[j] == "\\":
                    j += 2
                    continue
                if s[j] == '"':
                    j = scan_string(s, j + 1, line) + 1
                    continue
                depth += (s[j] == "{") - (s[j] == "}")
                j += 1
            if depth:
                raise LeyError("a `{` in this text is never closed", line)
            if lit:
                parts.append(A.Lit("".join(lit)))
                lit = []
            node = interpolation_node(s[i + 1:j - 1], line)
            if isinstance(node, list):
                parts.extend(node)
            else:
                parts.append(node)
            i = j
        elif c == "}":
            raise LeyError("a `}` in this text has no matching `{` (write `\\}` for a literal brace)", line)
        else:
            lit.append(c)
            i += 1
    if lit:
        parts.append(A.Lit("".join(lit)))
    return parts


def _cond_part(p, line, first):
    body = p[3:] if first else p[8:]
    head = split_top(body, ":")
    if len(head) < 2:
        raise LeyError("`{if ...}` needs a `:` after the condition", line)
    text = ":".join(head[1:])
    if text.startswith(" "):                  # `{if c: text}`: the one space after the colon is not part of the text
        text = text[1:]
    return parse_expr_str(head[0], line), parse_parts(text, line)


def interpolation_node(body, line):
    b = body.strip()
    if b.startswith("if "):
        pieces = split_top(b, "|")
        branches = [_cond_part(pieces[0], line, True)]
        otherwise = None
        for k, p in enumerate(pieces[1:], 1):
            if p.startswith("else if "):
                branches.append(_cond_part(p, line, False))
            elif k == len(pieces) - 1:
                otherwise = parse_parts(p, line)
            else:
                raise LeyError("in `{if ...}`, only the last alternative may be a plain text", line)
        return A.CondText(branches, otherwise)
    for word, (pre, post) in (("bold", ("**", "**")), ("italic", ("_", "_"))):
        if b.startswith(word + ":"):
            rest = b[len(word) + 1:]
            rest = rest[1:] if rest.startswith(" ") else rest
            return [A.Lit(pre)] + parse_parts(rest, line) + [A.Lit(post)]
    if b.startswith("link:"):
        pieces = split_top(b[5:], "|")
        if len(pieces) != 2:
            raise LeyError("`{link: words | https://address}` needs the words and the address, split by `|`", line)
        words = pieces[0][1:] if pieces[0].startswith(" ") else pieces[0]
        return [A.Lit("[")] + parse_parts(words.rstrip(), line) + [A.Lit("](")] + parse_parts(pieces[1].strip(), line) + [A.Lit(")")]
    if b.startswith("once:"):
        rest = b[5:]
        rest = rest[1:] if rest.startswith(" ") else rest
        return A.Variants("once", [parse_parts(rest, line), []], new_site())
    if b.startswith("option "):
        head = split_top(b[7:], ":")
        if len(head) >= 2:
            rest = ":".join(head[1:])
            alts = [parse_parts(x[1:] if x.startswith(" ") and k == 0 else x, line) for k, x in enumerate(split_top(rest, "|"))]
            if len(alts) < 2:
                raise LeyError("`{option n: a|b|c}` needs at least two alternatives", line)
            branches = [(parse_expr_str(f"({head[0]}) == {i}", line), alts[i - 1]) for i in range(1, len(alts))]
            return A.CondText(branches, alts[-1])
    for mode in ("cycle", "stick"):
        if b.startswith(mode + ":"):
            alts = [parse_parts(x, line) for x in split_top(b[len(mode) + 1:], "|")]
            return A.Variants(mode, alts, new_site())
    pieces = split_top(b, "|")
    if len(pieces) >= 2:
        return A.Variants("random", [parse_parts(x, line) for x in pieces], new_site())
    return A.Interp(parse_expr_str(b, line))


def make_text(raw, line):
    return A.Text(parse_parts(raw, line), line)


# --------------------------------------------------------------- parser
class Parser:
    def __init__(self, toks, filename=""):
        self.t = toks
        self.i = 0
        self.filename = filename

    # helpers --------------------------------------------------------
    def peek(self, k=0):
        return self.t[min(self.i + k, len(self.t) - 1)]

    def kind(self, k=0):
        return self.peek(k)[0]

    def val(self, k=0):
        return self.peek(k)[1]

    def line(self):
        return self.peek()[2]

    def fail(self, msg):
        raise LeyError(msg, self.line())

    def next(self):
        tok = self.peek()
        self.i += 1
        return tok

    def is_kw(self, w, k=0):
        return self.kind(k) == "NAME" and self.val(k) == w

    def is_op(self, o, k=0):
        return self.kind(k) == "OP" and self.val(k) == o

    def describe(self):
        k, v, _ = self.peek()
        return {"NEWLINE": "the end of the line", "INDENT": "an indent",
                "DEDENT": "the end of the block", "EOF": "the end of the file"}.get(k, f"`{v}`")

    def expect_kw(self, w):
        if not self.is_kw(w):
            self.fail(f"expected `{w}` here, found {self.describe()}")
        self.next()

    def expect_op(self, o):
        if not self.is_op(o):
            self.fail(f"expected `{o}` here, found {self.describe()}")
        self.next()

    def expect_kind(self, k):
        if self.kind() != k:
            self.fail(f"expected {k.lower()} here, found {self.describe()}")
        return self.next()

    def ident(self):
        if self.kind() != "NAME":
            self.fail(f"expected a name here, found {self.describe()}")
        v = self.val()
        if v in RESERVED:
            self.fail(f"`{v}` is a reserved word and cannot be used as a name")
        return self.next()[1]

    def scene_ref(self):
        """A scene or event name, possibly from a library: `booth` or `port.booth`."""
        name = self.ident()
        while self.is_op("."):
            self.next()
            name += "." + self.ident()
        return name

    def newline(self):
        self.expect_kind("NEWLINE")

    def reserved_as_name(self):
        if (self.kind() == "NAME" and self.val() in RESERVED and self.kind(1) == "OP"
                and self.val(1) in ("=", "+=", "-=", "*=", "/=", ":", ".")):
            self.fail(f"`{self.val()}` is a reserved word and cannot be used as a name")

    # file -----------------------------------------------------------
    def file(self):
        items = []
        while self.kind() != "EOF":
            items.append(self.top_item())
        return items

    def top_item(self):
        self.reserved_as_name()
        k, v = self.kind(), self.val()
        if k != "NAME":
            self.fail(f"unexpected {self.describe()} at the top level")
        handlers = {"import": self.import_, "enum": self.enum, "entity": self.entity,
                    "trait": self.trait, "fn": self.fn, "scene": self.scene,
                    "sequence": self.sequence, "rule": self.rule, "event": self.event_decl,
                    "relation": self.relation, "record": self.record,
                    "modifier": self.modifier, "grammar": self.grammar}
        if v in handlers:
            return handlers[v]()
        if v in RESERVED:
            self.fail(f"`{v}` cannot start a declaration here")
        if self.kind(1) == "NAME" and self.val(1) not in RESERVED and self.kind(2) == "NEWLINE":
            return self.instance()
        return self.var_decl()

    def import_(self):
        line = self.line()
        self.next()
        parts = [self.ident()]
        while self.is_op("."):
            self.next()
            parts.append(self.ident())
        alias = None
        if self.is_kw("as"):
            self.next()
            alias = self.ident()
        self.newline()
        return A.ImportDecl(".".join(parts), alias, line)

    def enum(self):
        line = self.line()
        self.next()
        name = self.ident()
        self.expect_op("=")
        vals = [self.ident()]
        while self.is_op("|"):
            self.next()
            vals.append(self.ident())
        self.newline()
        return A.EnumDecl(name, vals, line)

    def grammar(self):
        line = self.line()
        self.next()
        name = self.ident()
        self.newline()
        self.expect_kind("INDENT")
        if self.kind() == "DEDENT":
            self.fail("a grammar needs at least one rule, for example `start = \"...\"`")
        rules = []
        while self.kind() != "DEDENT":
            rline = self.line()
            rname = self.ident()
            self.expect_op("=")
            alts, weights = [], []
            while True:
                if self.kind() != "TEXT":
                    self.fail(f"a grammar rule is quoted text, or several joined with `|`, found {self.describe()}")
                _, raw, ln = self.next()
                alts.append(make_text(raw, ln))
                if self.kind() == "PERCENT":
                    weights.append(int(float(self.next()[1]) * 100 + 0.5))
                else:
                    weights.append(None)
                if not self.is_op("|"):
                    break
                self.next()
            self.newline()
            rules.append(A.GrammarRule(rname, alts, rline, weights if any(w is not None for w in weights) else None))
        self.next()
        return A.GrammarDecl(name, rules, line)

    def event_decl(self):
        line = self.line()
        self.next()
        name = self.ident()
        params = self.params() if self.is_op("(") else []
        self.newline()
        return A.EventDecl(name, params, line)

    def var_decl(self):
        line = self.line()
        name = self.ident()
        typ = None
        if self.is_op(":"):
            self.next()
            typ = self.type()
        self.expect_op("=")
        value = self.expr()
        self.newline()
        return A.VarDecl(name, typ, value, line)

    def instance(self):
        line = self.line()
        typ = self.ident()
        name = self.ident()
        if typ == "player":                      # `player Hero` declares the player character, always called `player`
            typ, name = name, "player"
        self.newline()
        values = []
        if self.kind() == "INDENT":
            self.next()
            while self.kind() != "DEDENT":
                f = self.ident()
                self.expect_op("=")
                values.append((f, self.expr()))
                self.newline()
            self.next()
        return A.InstanceDecl(typ, name, values, line)

    def record(self):
        line = self.line()
        self.next()
        name = self.ident()
        self.newline()
        self.expect_kind("INDENT")
        fields = []
        while self.kind() != "DEDENT":
            f = self.ident()
            self.expect_op(":")
            typ = self.type()
            val = None
            if self.is_op("="):
                self.next()
                val = self.expr()
            self.newline()
            fields.append(A.FieldDecl(f, typ, val))
        self.next()
        return A.RecordDecl(name, fields, line)

    def relation(self):
        line = self.line()
        self.next()
        name = self.ident()
        self.expect_op(":")
        typ = self.type()
        val = None
        if self.is_op("="):
            self.next()
            val = self.expr()
        self.expect_kw("between")
        a = self.ident()
        self.expect_kw("and")
        b = self.ident()
        sym = False
        if self.is_kw("symmetric"):
            self.next()
            sym = True
        self.newline()
        return A.RelationDecl(name, typ, val, a, b, sym, line)

    def entity(self):
        line = self.line()
        self.next()
        name = self.ident()
        parent, traits = None, []
        if self.is_kw("is"):
            self.next()
            parent = self.ident()
        if self.is_kw("has"):
            self.next()
            traits.append(self.ident())
            while self.is_op(","):
                self.next()
                traits.append(self.ident())
        self.newline()
        fields, fns, triggers = [], [], []
        if self.kind() == "INDENT":
            self.next()
            while self.kind() != "DEDENT":
                self.member(fields, fns, triggers, None)
            self.next()
        return A.EntityDecl(name, parent, traits, fields, fns, triggers, line)

    def trait(self):
        line = self.line()
        self.next()
        name = self.ident()
        self.newline()
        self.expect_kind("INDENT")
        fields, fns, triggers, requires = [], [], [], []
        while self.kind() != "DEDENT":
            self.member(fields, fns, triggers, requires)
        self.next()
        return A.TraitDecl(name, fields, fns, triggers, requires, line)

    def member(self, fields, fns, triggers, requires):
        if self.is_kw("fn"):
            return fns.append(self.fn())
        if self.is_kw("every") or self.is_kw("on") or self.is_kw("whenever"):
            return triggers.append(self.trigger())
        if self.is_kw("requires"):
            if requires is None:
                self.fail("`requires` can only be used inside a trait")
            self.next()
            if self.is_kw("fn"):
                self.next()
                self.ident()
                self.params()
                if self.is_op("->"):
                    self.next()
                    self.type()
            else:
                n = self.ident()
                self.expect_op(":")
                self.type()
                requires.append(n)
            return self.newline()
        name = self.ident()
        typ, val = None, None
        if self.is_op(":"):
            self.next()
            typ = self.type()
        if self.is_op("="):
            self.next()
            val = self.expr()
        self.newline()
        fields.append(A.FieldDecl(name, typ, val))

    def fn(self):
        line = self.line()
        self.next()
        name = self.ident()
        params = self.params()
        if self.is_op("->"):
            self.next()
            self.type()
        body = self.block()
        return A.FnDecl(name, params, body, line)

    def params(self):
        self.expect_op("(")
        out = []
        while not self.is_op(")"):
            prm = A.Param(self.ident())
            out.append(prm)
            if self.is_op(":"):
                self.next()
                self.type()
            if self.is_op("="):
                self.next()
                prm.default = self.expr()
            elif out[:-1] and out[-2].default is not None:
                self.fail(f"`{prm.name}` has no default, but the parameter before it has one; put the parameters with defaults last")
            if self.is_op(","):
                self.next()
            elif not self.is_op(")"):
                self.fail(f"expected `,` or `)` here, found {self.describe()}")
        self.next()
        return out

    def type(self):
        if self.is_op("("):
            self.next()
            args = [self.type()]
            while self.is_op(","):
                self.next()
                args.append(self.type())
            self.expect_op(")")
            return A.TypeRef("tuple", args)
        if self.kind() != "NAME":
            self.fail(f"expected a type here, found {self.describe()}")
        name = self.next()[1]
        t = A.TypeRef(name)
        if name in ("int", "double"):
            if self.is_op("["):
                self.next()
                t.lo = self.signed()
                self.expect_op("..")
                t.hi = self.signed()
                self.expect_op("]")
        elif name in ("list", "set", "stack", "queue", "deque", "pqueue", "counter", "grid"):
            self.expect_op("[")
            t.args = [self.type()]
            self.expect_op("]")
        elif name == "map":
            self.expect_op("[")
            t.args = [self.type()]
            self.expect_op(",")
            t.args.append(self.type())
            self.expect_op("]")
        elif name in RESERVED:
            self.fail(f"`{name}` is not a type")
        return t

    def signed(self):
        neg = False
        if self.is_op("-"):
            self.next()
            neg = True
        if self.kind() not in ("INT", "DOUBLE"):
            self.fail(f"expected a number here, found {self.describe()}")
        k, v, _ = self.next()
        n = int(v) if k == "INT" else float(v)
        return -n if neg else n

    # scenes and rules ----------------------------------------------
    def sequence(self):
        self.next()
        name = self.ident()
        self.newline()
        self.expect_kind("INDENT")
        scenes = []
        while self.kind() != "DEDENT":
            if not self.is_kw("scene"):
                self.fail("only scenes can go inside a sequence")
            s = self.scene(in_sequence=True)
            s.sequence = name
            scenes.append(s)
        self.next()
        return scenes

    def scene(self, in_sequence=False):
        line = self.line()
        self.next()
        name = self.ident()
        params = self.params() if self.is_op("(") else []
        when, priority, once, takes = None, 0, False, None
        whenever, on_event = None, None
        cooldown, chance, tags = None, None, []
        always = False
        # one-line header: `scene s always`, `scene s once`, `scene s when COND [once]`
        if self.is_kw("always"):
            self.next()
            always = True
        elif self.is_kw("once"):
            self.next()
            once = True
        elif self.is_kw("when"):
            self.next()
            when = self.expr()
            if self.is_kw("once"):
                self.next()
                once = True
        self.newline()
        self.expect_kind("INDENT")
        while True:
            self.reserved_as_name()
            if self.is_kw("always"):
                self.next()
                always = True
                self.newline()
            elif self.is_kw("when"):
                self.next()
                when = self.expr()
                self.newline()
            elif self.is_kw("priority"):
                self.next()
                priority = self.signed_int()
                self.newline()
            elif self.is_kw("once"):
                self.next()
                once = True
                self.newline()
            elif self.is_kw("takes"):
                st = self.takes()
                takes = (st.n, st.unit)
            elif self.is_kw("unless") and not self.line_opens_block():
                self.next()
                neg = A.Unary("not", self.expr(), self.line())
                when = neg if when is None else A.BoolOp("and", when, neg)
                self.newline()
            elif self.is_kw("cooldown") and self.kind(1) == "INT":
                self.next()
                n = int(self.next()[1])
                cooldown = (n, self.ident())
                self.newline()
            elif self.is_kw("chance") and self.kind(1) == "PERCENT":
                self.next()
                chance = float(self.next()[1]) / 100
                self.newline()
            elif self.is_kw("tag") and self.kind(1) == "TEXT":
                self.next()
                tags.append(self.next()[1])
                while self.is_op(","):
                    self.next()
                    tags.append(self.expect_kind("TEXT")[1])
                self.newline()
            elif self.is_kw("whenever"):
                self.next()
                whenever = self.expr()
                self.newline()
            elif self.is_kw("on") and self.is_kw("event", 1):
                self.next()
                self.next()
                on_event = self.ident()
                self.newline()
            else:
                break
        if always and (when is not None or whenever is not None or on_event):
            raise LeyError(f"scene `{name}` says `always` but also has its own trigger. Use one or the other", line)
        # `always`, or a bare `once`, means "eligible as soon as it can be"
        if not in_sequence and when is None and whenever is None and on_event is None and (always or once):
            when = A.Bool(True)
        if when is not None and (whenever is not None or on_event):
            raise LeyError(f"scene `{name}` has both `when` and a trigger. A scene is either picked by `when` "
                           f"or started by `whenever` / `on event`, not both", line)
        body = []
        while self.kind() != "DEDENT":
            body.append(self.stmt())
        self.next()
        sc = A.SceneDecl(name, params, when, priority, once, takes, body, line, self.filename)
        sc.whenever, sc.on_event = whenever, on_event
        sc.cooldown, sc.chance, sc.tags = cooldown, chance, tags
        return sc

    def modifier(self):
        line = self.line()
        self.next()
        name = self.ident()
        self.newline()
        self.expect_kind("INDENT")
        priority, clauses = 0, []
        while self.kind() != "DEDENT":
            if self.is_kw("priority"):
                self.next()
                priority = self.signed_int()
                self.newline()
            elif self.is_kw("while"):
                self.next()
                cond = self.expr()
                var, it = None, None
                if self.is_op(","):
                    self.next()
                    self.expect_kw("for")
                    self.expect_kw("each")
                    var = self.ident()
                    self.expect_kw("in")
                    it = self.expr()
                body = self.block()
                for st in body:
                    if not isinstance(st, A.Assign):
                        raise LeyError("inside a modifier only changes like `x += 2`, `x -= 10%` or `x = 5` are allowed", line)
                clauses.append((cond, var, it, body))
            else:
                self.fail(f"a modifier needs `while ...`, found {self.describe()}")
        self.next()
        return A.ModifierDecl(name, priority, clauses, line)

    def takes(self):
        line = self.line()
        self.next()
        n = int(self.expect_kind("INT")[1])
        unit = self.ident()
        self.newline()
        return A.Takes(n, unit, line)

    def rule(self):
        line = self.line()
        self.next()
        name = self.ident()
        self.newline()
        self.expect_kind("INDENT")
        triggers, priority, cooldown = [], 0, None
        while self.kind() != "DEDENT":
            if self.is_kw("priority"):
                self.next()
                priority = self.signed_int()
                self.newline()
            elif self.is_kw("cooldown") and self.kind(1) == "INT":
                self.next()
                n = int(self.next()[1])
                cooldown = (n, self.ident())
                self.newline()
            elif self.is_kw("every") or self.is_kw("on") or self.is_kw("whenever"):
                triggers.append(self.trigger())
            else:
                self.fail(f"a rule needs `every ...`, `on event ...` or `whenever ...`, found {self.describe()}")
        self.next()
        for tr in triggers:
            tr.rule, tr.cooldown = name, cooldown
        rd = A.RuleDecl(name, triggers, priority, line)
        rd.cooldown = cooldown
        return rd

    def trigger(self):
        line = self.line()
        if self.is_kw("every"):
            self.next()
            count = 1
            if self.kind() == "INT":
                count = int(self.next()[1])
            unit = self.ident()
            tr = A.Trigger("every", count=count, unit=unit, line=line)
            while self.is_op(","):
                self.next()
                if self.is_kw("chance") and self.kind(1) == "PERCENT":
                    self.next()
                    tr.chance = float(self.next()[1]) / 100
                else:
                    self.expect_kw("for")
                    self.expect_kw("each")
                    tr.each_var = self.ident()
                    self.expect_kw("in")
                    tr.each_expr = self.expr()
        elif self.is_kw("whenever"):
            self.next()
            tr = A.Trigger("whenever", line=line)
            tr.cond = self.expr()
            if self.is_op(","):
                self.next()
                self.expect_kw("for")
                self.expect_kw("each")
                tr.each_var = self.ident()
                self.expect_kw("in")
                tr.each_expr = self.expr()
        else:
            self.next()
            self.expect_kw("event")
            tr = A.Trigger("on", event=self.ident(), line=line)
            if self.is_op("("):
                self.next()
                while not self.is_op(")"):
                    tr.event_params.append(self.ident())
                    if self.is_op(","):
                        self.next()
                self.next()
        tr.body = self.block()
        return tr

    # statements -----------------------------------------------------
    def block(self):
        self.newline()
        self.expect_kind("INDENT")
        out = []
        while self.kind() != "DEDENT":
            out.append(self.stmt())
        self.next()
        return out

    def args(self):
        self.expect_op("(")
        out = []
        while not self.is_op(")"):
            name = None
            if self.kind() == "NAME" and self.is_op("=", 1):
                name = self.next()[1]
                self.next()
            e = self.expr()
            line = self.line()
            if self.is_kw("where") or self.is_kw("by"):
                if not (isinstance(e, A.Compare) and e.op == "in" and isinstance(e.l, A.Name)):
                    self.fail("a query reads like `n in Npc where n.mood < 20` or `n in Npc by n.mood`")
                where = by = None
                if self.is_kw("where"):
                    self.next()
                    where = self.expr()
                if self.is_kw("by"):
                    self.next()
                    by = self.expr()
                e = A.Query(e.l.id, e.r, where, by, line)
            elif self.is_kw("for"):
                e = self.comp_tail(e, line)
            out.append((name, e))
            if self.is_op(","):
                self.next()
            elif not self.is_op(")"):
                self.fail(f"expected `,` or `)` here, found {self.describe()}")
        self.next()
        return out

    def stmt(self):
        k, v, line = self.peek()
        if k == "TEXT":
            self.next()
            self.newline()
            return A.Narrate(make_text(v, line))
        if k != "NAME":
            self.fail(f"a statement cannot start with {self.describe()}")
        if v == "let":
            self.next()
            name = self.ident()
            if not self.is_op("="):
                self.fail(f"`let {name}` needs `=` and a value, for example `let {name} = 0`")
            self.next()
            node = A.Assign([A.Name(name, line)], "=", self.expr(), line)
            node.let = True
            self.newline()
            return node
        self.reserved_as_name()
        if v in ("call", "fire"):
            self.next()
            name = self.scene_ref()
            args = self.args() if self.is_op("(") else []
            node = (A.CallScene if v == "call" else A.Fire)(name, args, line)
            if v == "fire" and self.is_kw("after"):
                self.next()
                n = int(self.expect_kind("INT")[1])
                node.after = (n, self.ident())
            elif v == "fire" and self.is_kw("at"):
                self.next()
                unit = self.ident()
                node.at = (unit, self.sum())
            self.newline()
            return node
        if v == "after":
            self.next()
            n = int(self.expect_kind("INT")[1])
            unit = self.ident()
            return A.After(n, unit, self.block(), line)
        if v == "unless":
            self.next()
            cond = A.Unary("not", self.expr(), line)
            body = self.block()
            orelse = []
            if self.is_kw("else"):
                self.next()
                orelse = self.block()
            return A.If(cond, body, orelse, line, True)
        if v == "repeat":
            self.next()
            count = self.expr()
            if self.is_kw("times"):
                self.next()
            return A.Repeat(count, self.block(), line)
        if v == "while":
            self.next()
            cond = self.expr()
            return A.While(cond, self.block(), line)
        if v in ("stop", "skip"):
            self.next()
            self.newline()
            return (A.Stop if v == "stop" else A.Skip)(line)
        if v == "todo":
            self.next()
            _, raw, ln = self.expect_kind("TEXT")
            self.newline()
            return A.Todo(make_text(raw, ln), line)
        if v in ("gain", "lose"):
            self.next()
            return self.gain_tail(None, 1 if v == "gain" else -1, line)
        if v == "return":
            self.next()
            val = None
            if self.kind() != "NEWLINE":
                val = self.expr()
            self.newline()
            return A.Return(val, line)
        if v == "continue":
            self.next()
            self.newline()
            return A.Continue(line)
        if v == "image" and self.kind(1) == "TEXT":
            self.next()
            _, file, ln = self.next()
            alt = ""
            if self.is_kw("alt"):
                self.next()
                _, alt, _ = self.next()
            self.newline()
            return A.Narrate(make_text(f"![{alt}]({file})", ln))
        if v == "pause":
            self.next()
            raw, pln = "Next", line
            if self.kind() == "TEXT":
                _, raw, pln = self.next()
            self.newline()
            return A.Hub([A.HubOption(make_text(raw, pln), None, [], pln)], line, False, False)
        if v == "finish_game":
            self.next()
            txt = None
            if self.kind() == "TEXT":
                _, raw, ln = self.next()
                txt = make_text(raw, ln)
            self.newline()
            return A.Finish(txt, line)
        if v == "force":
            self.next()
            self.expect_kw("next")
            name = self.scene_ref()
            args = self.args() if self.is_op("(") else []
            self.newline()
            return A.Force(name, args, line)
        if v == "takes":
            return self.takes()
        if v == "first_time":
            self.next()
            body = self.block()
            orelse = []
            if self.is_kw("else"):
                self.next()
                orelse = self.block()
            return A.FirstTime(body, orelse, new_site())
        if v == "if":
            return self.if_()
        if v == "for":
            self.next()
            self.expect_kw("each")
            names = [self.ident()]
            while self.is_op(","):
                self.next()
                names.append(self.ident())
            self.expect_kw("in")
            it = self.expr()
            where = None
            if self.is_kw("where"):
                self.next()
                where = self.expr()
            node = A.ForEach(names, it, self.block(), line)
            node.where = where
            return node
        if v == "match":
            return self.match()
        if v in ("hub", "choice"):
            return self.hub()
        if v in RESERVED:
            self.fail(f"`{v}` cannot start a statement here")
        first = self.postfix()
        if self.kind() == "NAME" and self.val() in ("gains", "loses"):
            sign = 1 if self.val() == "gains" else -1
            self.next()
            return self.gain_tail(first, sign, line)
        targets = [first]
        while self.is_op(","):
            self.next()
            targets.append(self.postfix())
        if self.kind() == "OP" and self.val() in ("=", "+=", "-=", "*=", "/="):
            op = self.next()[1]
            if len(targets) > 1 and op != "=":
                self.fail("setting several names at once only works with `=`, for example `a, b = (1, 2)`")
            value = self.expr()
            node = A.Assign(targets, op, value, line)
            self.duration(node)
            if (node.lasting or node.until is not None) and len(targets) > 1:
                self.fail("a temporary change (`lasting`, `until`) works on one variable at a time")
            self.newline()
            return node
        if len(targets) == 1 and isinstance(first, A.Call):
            self.newline()
            return A.ExprStmt(first)
        self.fail("this line is not a statement. Did you mean to assign a value with `=`?")

    def signed_int(self):
        neg = False
        if self.is_op("-"):
            self.next()
            neg = True
        n = int(self.expect_kind("INT")[1])
        return -n if neg else n

    def line_opens_block(self):
        k = 0
        while self.kind(k) not in ("NEWLINE", "EOF"):
            k += 1
        return self.kind(k + 1) == "INDENT"

    def duration(self, node):
        """Optional `lasting 3 days` or `until <condition>` after a change."""
        if self.is_kw("lasting"):
            self.next()
            n = int(self.expect_kind("INT")[1])
            node.lasting = (n, self.ident())
        elif self.is_kw("until"):
            self.next()
            node.until = self.expr()

    def gain_tail(self, subject, sign, line):
        """ann gains 10 gold | ann loses 10% mood | gold gains 5 | ann gains Armed | items gains "sword" | gain 10 gold"""
        if self.kind() in ("INT", "DOUBLE", "PERCENT"):
            amount = self.sum()
            toward = None
            if self.is_kw("toward"):
                self.next()
                toward = self.next()[1] if self.kind() == "NAME" and self.val() in ("max", "min") else self.sum()
            field = None
            if self.kind() == "NAME" and self.val() not in ("lasting", "until"):
                field = self.ident()
            if field is not None:
                target = A.Attr(subject, field, line) if subject is not None else A.Name(field, line)
            elif subject is not None:
                target = subject
            else:
                self.fail("`gain` needs to say what you gain, for example `gain 10 gold`")
            node = A.Assign([target], "+=" if sign > 0 else "-=", amount, line)
            node.gain = True
            node.toward = toward
            if toward is not None and not isinstance(amount, A.Pct):
                self.fail("`toward` goes with a percentage, for example `gains 20% toward 100`")
            self.duration(node)
            self.newline()
            return node
        if subject is None:
            self.fail("`gain` and `lose` need an amount, for example `gain 10 gold`")
        item = self.expr()
        self.newline()
        return A.GainItem(subject, item, sign, line)

    def if_(self):
        line = self.line()
        self.next()
        cond = self.expr()
        body = self.block()
        orelse = []
        if self.is_kw("else"):
            self.next()
            if self.is_kw("if"):
                orelse = [self.if_()]
            else:
                orelse = self.block()
        return A.If(cond, body, orelse, line)

    def match(self):
        line = self.line()
        self.next()
        subject = self.expr()
        self.newline()
        self.expect_kind("INDENT")
        arms, orelse = [], []
        while self.kind() != "DEDENT":
            if self.is_kw("else"):
                self.next()
                orelse = self.block()
            else:
                exprs = [self.expr()]
                while self.is_op(","):
                    self.next()
                    exprs.append(self.expr())
                arms.append((exprs, self.block()))
        self.next()
        return A.Match(subject, arms, orelse, line)

    def hub(self):
        line = self.line()
        word = self.next()[1]
        once_each = False
        if self.is_kw("once"):
            self.next()
            self.expect_kw("each")
            once_each = True
        self.newline()
        self.expect_kind("INDENT")
        if self.kind() == "DEDENT":
            self.fail(f"a {word} needs at least one option")
        options = []
        while self.kind() != "DEDENT":
            if self.is_kw("else"):
                eline = self.line()
                self.next()
                self.newline()
                self.expect_kind("INDENT")
                body = []
                while self.kind() != "DEDENT":
                    body.append(self.stmt())
                self.next()
                if self.kind() != "DEDENT":
                    self.fail("`else` must be the last option")
                if not options:
                    self.fail(f"`else` needs at least one option above it in the {word}")
                options.append(A.HubOption(make_text("", eline), None, body, eline, fallback=True))
                break
            if self.is_kw("for"):
                self.next()
                self.expect_kw("each")
                names = [self.ident()]
                while self.is_op(","):
                    self.next()
                    names.append(self.ident())
                self.expect_kw("in")
                src = self.expr()
                where = None
                if self.is_kw("where"):
                    self.next()
                    where = self.expr()
                self.newline()
                self.expect_kind("INDENT")
                if self.kind() == "DEDENT":
                    self.fail("`for each` in a hub needs at least one option under it")
                while self.kind() != "DEDENT":
                    o = self.hub_option()
                    o.each = (names, src, where)
                    options.append(o)
                self.next()
            else:
                options.append(self.hub_option())
        self.next()
        return A.Hub(options, line, word == "hub", once_each)

    def hub_option(self):
        if self.kind() != "TEXT":
            self.fail(f"a hub option starts with quoted text or `for each`, found {self.describe()}")
        _, raw, ln = self.next()
        label = None
        if self.is_kw("as"):
            self.next()
            label = self.ident()
        guard = None
        if self.is_kw("if"):
            self.next()
            guard = self.expr()
        elif self.is_kw("unless"):
            self.next()
            guard = A.Unary("not", self.expr(), ln)
        needs, once = None, False
        if self.is_kw("needs"):
            self.next()
            needs = self.expr()
        greyed = False
        if self.is_kw("once"):
            self.next()
            once = True
            if self.is_kw("greyed"):
                self.next()
                greyed = True
        self.newline()
        self.expect_kind("INDENT")
        hint = None
        if self.is_kw("hint") and self.kind(1) == "TEXT":
            self.next()
            _, hraw, hln = self.next()
            hint = make_text(hraw, hln)
            self.newline()
        body = []
        while self.kind() != "DEDENT":
            body.append(self.stmt())
        self.next()
        return A.HubOption(make_text(raw, ln), guard, body, ln, hint, needs, once, greyed, label=label)

    # expressions ----------------------------------------------------
    def expr(self):
        e = self.or_()
        while self.is_op("??"):
            self.next()
            e = A.Coalesce(e, self.or_())
        if self.is_kw("if"):
            self.next()
            cond = self.or_()
            self.expect_kw("else")
            return A.Ternary(cond, e, self.expr())
        return e

    def or_(self):
        e = self.and_()
        while self.is_kw("or"):
            self.next()
            e = A.BoolOp("or", e, self.and_())
        return e

    def and_(self):
        e = self.not_()
        while self.is_kw("and"):
            self.next()
            e = A.BoolOp("and", e, self.not_())
        return e

    def not_(self):
        if self.is_kw("not"):
            line = self.line()
            self.next()
            return A.Unary("not", self.not_(), line)
        return self.comparison()

    def rng(self):
        e = self.sum()
        if self.is_op(".."):
            line = self.line()
            self.next()
            return A.Range(e, self.sum(), line)
        return e

    def comparison(self):
        e = self.rng()
        line = self.line()
        if self.kind() == "OP" and self.val() in ("==", "!=", "<", "<=", ">", ">="):
            op = self.next()[1]
            e = A.Compare(op, e, self.rng(), line)
        elif self.is_kw("in"):
            self.next()
            e = A.Compare("in", e, self.rng(), line)
        elif self.is_kw("not") and self.is_kw("in", 1):
            self.next()
            self.next()
            e = A.Compare("not in", e, self.rng(), line)
        if self.kind() == "OP" and self.val() in ("==", "!=", "<", "<=", ">", ">="):
            self.fail("comparisons cannot be chained; use `and` (for example `1 < x and x < 5`)")
        return e

    def sum(self):
        e = self.term()
        while self.kind() == "OP" and self.val() in ("+", "-"):
            line = self.line()
            op = self.next()[1]
            e = A.Bin(op, e, self.term(), line)
        return e

    def term(self):
        e = self.unary()
        while self.kind() == "OP" and self.val() in ("*", "/", "%"):
            line = self.line()
            op = self.next()[1]
            e = A.Bin(op, e, self.unary(), line)
        return e

    def unary(self):
        if self.is_op("-"):
            line = self.line()
            self.next()
            return A.Unary("-", self.unary(), line)
        return self.postfix()

    def postfix(self):
        e = self.primary()
        while True:
            line = self.line()
            if self.is_op("."):
                self.next()
                e = A.Attr(e, self.ident(), line)
            elif self.is_op("["):
                self.next()
                if self.is_op(":"):
                    self.next()
                    hi = None if self.is_op("]") else self.expr()
                    self.expect_op("]")
                    e = A.Slice(e, None, hi, line)
                else:
                    first = self.expr()
                    if self.is_op(":"):
                        self.next()
                        hi = None if self.is_op("]") else self.expr()
                        self.expect_op("]")
                        e = A.Slice(e, first, hi, line)
                    else:
                        args = [first]
                        while self.is_op(","):
                            self.next()
                            args.append(self.expr())
                        self.expect_op("]")
                        e = A.Index(e, args, line)
            elif self.is_op("("):
                e = A.Call(e, self.args(), line)
            else:
                return e

    def comp_tail(self, expr, line):
        """... for n in Npc where n.mood < 20"""
        self.expect_kw("for")
        var = self.ident()
        self.expect_kw("in")
        src = self.or_()
        where = None
        if self.is_kw("where"):
            self.next()
            where = self.expr()
        return A.ListComp(expr, var, src, where, line)

    def primary(self):
        k, v, line = self.peek()
        if k == "INT":
            self.next()
            return A.Num(int(v))
        if k == "DOUBLE":
            self.next()
            return A.Num(float(v))
        if k == "PERCENT":
            self.next()
            num = float(v) if "." in v else int(v)
            if self.is_kw("of"):
                self.next()
                return A.PctOf(num, self.postfix(), line)
            return A.Pct(num)
        if k == "TEXT":
            self.next()
            return make_text(v, line)
        if k == "NAME" and v in ("true", "false"):
            self.next()
            return A.Bool(v == "true")
        if k == "NAME":
            return A.Name(self.ident(), line)
        if self.is_op("("):
            self.next()
            if self.is_op(")"):
                self.next()
                return A.TupleLit([])
            e = self.expr()
            if self.is_op(","):
                items = [e]
                while self.is_op(","):
                    self.next()
                    if self.is_op(")"):
                        break
                    items.append(self.expr())
                self.expect_op(")")
                return A.TupleLit(items)
            self.expect_op(")")
            return e
        if self.is_op("["):
            self.next()
            items = []
            while not self.is_op("]"):
                items.append(self.expr())
                if len(items) == 1 and self.is_kw("for"):
                    comp = self.comp_tail(items[0], self.line())
                    self.expect_op("]")
                    return comp
                if self.is_op(","):
                    self.next()
                elif not self.is_op("]"):
                    self.fail(f"expected `,` or `]` here, found {self.describe()}")
            self.next()
            return A.ListLit(items)
        if self.is_op("{"):
            self.next()
            if self.is_op("}"):
                self.next()
                return A.MapLit([])
            first = self.expr()
            if self.is_op(":"):
                pairs = []
                self.next()
                pairs.append((first, self.expr()))
                while self.is_op(","):
                    self.next()
                    if self.is_op("}"):
                        break
                    key = self.expr()
                    if not self.is_op(":"):
                        self.fail("a map needs `key: value` for every item; a set has only values")
                    self.next()
                    pairs.append((key, self.expr()))
                self.expect_op("}")
                return A.MapLit(pairs)
            items = [first]
            while self.is_op(","):
                self.next()
                if self.is_op("}"):
                    break
                items.append(self.expr())
            self.expect_op("}")
            return A.SetLit(items)
        self.fail(f"expected a value here, found {self.describe()}")


def parse_source(src, filename=""):
    return Parser(tokenize(src), filename).file()
