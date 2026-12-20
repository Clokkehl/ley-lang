#!/usr/bin/env python3
"""Reference prototype for GRAMMAR.md.

A small hand-written recursive-descent parser that accepts exactly the
syntax in GRAMMAR.md. It exists to check the grammar against real files
and examples before the Rust compiler is written. It builds no tree; it
only reports whether the input is valid and where the first error is.

Usage:  python3 tools/check_grammar.py FILE [FILE ...]
        python3 tools/check_grammar.py --selftest
"""
import sys

RESERVED = {
    "scene", "once", "always", "takes", "finish_game", "rule", "entity", "trait", "is",
    "has", "requires", "hub", "choice", "pause", "toward", "call", "return", "continue", "when",
    "priority", "fn", "enum", "force", "sequence", "every", "on", "event",
    "fire", "if", "else", "for", "each", "in", "match", "and", "or", "not",
    "true", "false", "import", "as", "first_time", "relation", "record",
    "whenever", "modifier", "while", "after", "unless", "repeat", "stop", "skip", "todo",
    "gain", "gains", "lose", "loses", "lasting", "until", "cooldown", "where", "by", "let", "grammar",
}


class LeyError(Exception):
    def __init__(self, msg, line):
        super().__init__(f"line {line}: {msg}")
        self.line = line


class MissingError(LeyError):
    """A missing item (absent key, position outside a list, empty query). `a ?? b` catches exactly these."""


# ---------------------------------------------------------------- lexer
OPS3 = []
OPS2 = ["==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "->", "..", "??"]
OPS1 = "+-*/%<>=()[]{},.:|"


def scan_string(s, j, lineno):
    """s[j-1] is an opening quote. Return the index of its closing quote.
    Inside { } a nested quoted text may appear, as in Python f-strings."""
    depth = 0
    n = len(s)
    while j < n:
        c = s[j]
        if c == "\\":
            j += 2
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth = max(depth - 1, 0)
        elif c == '"':
            if depth == 0:
                return j
            j = scan_string(s, j + 1, lineno)
        j += 1
    raise LeyError("this text is missing its closing quote (or a `{` in it is never closed)", lineno)


def lex_line(s, lineno, depth):
    """Lex one physical line (without indentation). Returns (tokens, depth)."""
    toks = []
    i = 0
    n = len(s)
    while i < n:
        c = s[i]
        if c == " ":
            i += 1
        elif c == "#":
            break
        elif c == '"':
            j = scan_string(s, i + 1, lineno)
            toks.append(("TEXT", s[i + 1:j], lineno))
            i = j + 1
        elif c.isdigit():
            j = i
            while j < n and s[j].isdigit():
                j += 1
            kind = "INT"
            if j + 1 < n and s[j] == "." and s[j + 1].isdigit():
                j += 1
                while j < n and s[j].isdigit():
                    j += 1
                kind = "DOUBLE"
            # `25%` is a percentage when the % is glued to the number and no operand follows it
            if j < n and s[j] == "%" and (j + 1 >= n or not (s[j + 1].isalnum() or s[j + 1] in "_(-.")):
                toks.append(("PERCENT", s[i:j], lineno))
                i = j + 1
            else:
                toks.append((kind, s[i:j], lineno))
                i = j
        elif c.isalpha() or c == "_":
            j = i
            while j < n and (s[j].isalnum() or s[j] == "_"):
                j += 1
            toks.append(("NAME", s[i:j], lineno))
            i = j
        elif s[i:i + 2] in OPS2:
            toks.append(("OP", s[i:i + 2], lineno))
            i += 2
        elif c in OPS1:
            if c in "([{":
                depth += 1
            elif c in ")]}":
                depth -= 1
            toks.append(("OP", c, lineno))
            i += 1
        else:
            raise LeyError(f"unexpected character {c!r}", lineno)
    return toks, depth


def tokenize(src):
    toks = []
    indents = [0]
    depth = 0
    for lineno, raw in enumerate(src.split("\n"), 1):
        if depth == 0:
            if "\t" in raw[:len(raw) - len(raw.lstrip(" \t"))]:
                raise LeyError("tabs are not allowed for indentation; use 2 spaces", lineno)
            body = raw.lstrip(" ")
            if body == "" or body.startswith("#"):
                continue
            ind = len(raw) - len(body)
            if ind % 2:
                raise LeyError("indentation must be a multiple of 2 spaces", lineno)
            if ind > indents[-1]:
                if ind != indents[-1] + 2:
                    raise LeyError("indent by exactly 2 spaces per level", lineno)
                indents.append(ind)
                toks.append(("INDENT", "", lineno))
            else:
                while ind < indents[-1]:
                    indents.pop()
                    toks.append(("DEDENT", "", lineno))
                if ind != indents[-1]:
                    raise LeyError("this line does not line up with any block above", lineno)
            line_toks, depth = lex_line(body, lineno, depth)
        else:
            line_toks, depth = lex_line(raw.strip(), lineno, depth)
        toks.extend(line_toks)
        if depth == 0 and line_toks:
            toks.append(("NEWLINE", "", lineno))
        if depth < 0:
            raise LeyError("unmatched closing bracket", lineno)
    if depth:
        raise LeyError("a bracket is never closed", lineno)
    while len(indents) > 1:
        indents.pop()
        toks.append(("DEDENT", "", lineno))
    toks.append(("EOF", "", lineno))
    return toks


# --------------------------------------------------------------- parser
class Parser:
    def __init__(self, toks):
        self.t = toks
        self.i = 0

    # helpers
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

    def describe(self):
        k, v, _ = self.peek()
        return {"NEWLINE": "the end of the line", "INDENT": "an indent",
                "DEDENT": "the end of the block", "EOF": "the end of the file"}.get(k, f"`{v}`")

    def ident(self):
        if self.kind() != "NAME":
            self.fail(f"expected a name here, found {self.describe()}")
        v = self.val()
        if v in RESERVED:
            self.fail(f"`{v}` is a reserved word and cannot be used as a name")
        return self.next()[1]

    def scene_ref(self):
        self.ident()
        while self.is_op("."):
            self.next()
            self.ident()

    def newline(self):
        self.expect_kind("NEWLINE")

    def check_not_used_as_name(self):
        """A reserved word followed by `=`, `:` or `.` is being used as a name."""
        if (self.kind() == "NAME" and self.val() in RESERVED and self.kind(1) == "OP"
                and self.val(1) in ("=", "+=", "-=", "*=", "/=", ":", ".")):
            self.fail(f"`{self.val()}` is a reserved word and cannot be used as a name")

    # top level
    def file(self):
        while self.kind() != "EOF":
            self.top_item()

    def top_item(self):
        k, v = self.kind(), self.val()
        if k != "NAME":
            self.fail(f"unexpected {self.describe()} at the top level")
        self.check_not_used_as_name()
        handlers = {"import": self.import_, "enum": self.enum, "entity": self.entity,
                    "trait": self.trait, "fn": self.fn, "scene": self.scene,
                    "sequence": self.sequence, "rule": self.rule, "event": self.event_decl,
                    "relation": self.relation, "record": self.record, "modifier": self.modifier,
                    "grammar": self.grammar}
        if v in handlers:
            return handlers[v]()
        if v in RESERVED:
            self.fail(f"`{v}` cannot start a declaration here")
        if self.kind(1) == "NAME" and self.val(1) not in RESERVED and self.kind(2) == "NEWLINE":
            return self.instance()
        return self.var_decl()

    def import_(self):
        self.next()
        self.ident()
        while self.is_op("."):
            self.next()
            self.ident()
        if self.is_kw("as"):
            self.next()
            self.ident()
        self.newline()

    def enum(self):
        self.next()
        self.ident()
        self.expect_op("=")
        self.ident()
        while self.is_op("|"):
            self.next()
            self.ident()
        self.newline()

    def grammar(self):
        self.next()
        self.ident()
        self.newline()
        self.expect_kind("INDENT")
        if self.kind() == "DEDENT":
            self.fail("a grammar needs at least one rule, for example `start = \"...\"`")
        while self.kind() != "DEDENT":
            self.ident()
            self.expect_op("=")
            while True:
                if self.kind() != "TEXT":
                    self.fail(f"a grammar rule is quoted text, or several joined with `|`, found {self.describe()}")
                self.text(self.val())
                self.next()
                if self.kind() == "PERCENT":
                    self.next()
                if not self.is_op("|"):
                    break
                self.next()
            self.newline()
        self.next()

    def event_decl(self):
        self.next()
        self.ident()
        if self.is_op("("):
            self.params()
        self.newline()

    def record(self):
        self.next()
        self.ident()
        self.newline()
        self.expect_kind("INDENT")
        while self.kind() != "DEDENT":
            self.ident()
            self.expect_op(":")
            self.type()
            if self.is_op("="):
                self.next()
                self.expr()
            self.newline()
        self.next()

    def relation(self):
        self.next()
        self.ident()
        self.expect_op(":")
        self.type()
        if self.is_op("="):
            self.next()
            self.expr()
        self.expect_kw("between")
        self.ident()
        self.expect_kw("and")
        self.ident()
        if self.is_kw("symmetric"):
            self.next()
        self.newline()

    def var_decl(self):
        self.ident()
        if self.is_op(":"):
            self.next()
            self.type()
        self.expect_op("=")
        self.expr()
        self.newline()

    def instance(self):
        self.ident()
        self.ident()
        self.newline()
        if self.kind() == "INDENT":
            self.next()
            while self.kind() != "DEDENT":
                self.ident()
                self.expect_op("=")
                self.expr()
                self.newline()
            self.next()

    def entity(self):
        self.next()
        self.ident()
        if self.is_kw("is"):
            self.next()
            self.ident()
        if self.is_kw("has"):
            self.next()
            self.ident()
            while self.is_op(","):
                self.next()
                self.ident()
        self.newline()
        if self.kind() == "INDENT":
            self.next()
            while self.kind() != "DEDENT":
                self.member(allow_requires=False)
            self.next()

    def trait(self):
        self.next()
        self.ident()
        self.newline()
        self.expect_kind("INDENT")
        while self.kind() != "DEDENT":
            self.member(allow_requires=True)
        self.next()

    def member(self, allow_requires):
        if self.is_kw("fn"):
            return self.fn()
        if self.is_kw("every") or self.is_kw("on"):
            return self.trigger()
        if self.is_kw("requires"):
            if not allow_requires:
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
                self.ident()
                self.expect_op(":")
                self.type()
            return self.newline()
        self.ident()
        if self.is_op(":"):
            self.next()
            self.type()
        if self.is_op("="):
            self.next()
            self.expr()
        self.newline()

    def fn(self):
        self.next()
        self.ident()
        self.params()
        if self.is_op("->"):
            self.next()
            self.type()
        self.block()

    def params(self):
        self.expect_op("(")
        seen_default = False
        while not self.is_op(")"):
            pname = self.ident()
            if self.is_op(":"):
                self.next()
                self.type()
            if self.is_op("="):
                self.next()
                self.expr()
                seen_default = True
            elif seen_default:
                self.fail(f"`{pname}` has no default, but the parameter before it has one; put the parameters with defaults last")
            if self.is_op(","):
                self.next()
            elif not self.is_op(")"):
                self.fail(f"expected `,` or `)` here, found {self.describe()}")
        self.next()

    def type(self):
        if self.is_op("("):
            self.next()
            self.type()
            while self.is_op(","):
                self.next()
                self.type()
            self.expect_op(")")
            return
        if self.kind() != "NAME":
            self.fail(f"expected a type here, found {self.describe()}")
        name = self.next()[1]
        if name in ("int", "double"):
            if self.is_op("["):
                self.next()
                self.signed()
                self.expect_op("..")
                self.signed()
                self.expect_op("]")
        elif name in ("list", "set", "stack", "queue", "deque", "pqueue", "counter", "grid"):
            self.expect_op("[")
            self.type()
            self.expect_op("]")
        elif name == "map":
            self.expect_op("[")
            self.type()
            self.expect_op(",")
            self.type()
            self.expect_op("]")
        elif name in RESERVED:
            self.fail(f"`{name}` is not a type")

    def signed(self):
        if self.is_op("-"):
            self.next()
        if self.kind() not in ("INT", "DOUBLE"):
            self.fail(f"expected a number here, found {self.describe()}")
        self.next()

    # scenes and rules
    def sequence(self):
        self.next()
        self.ident()
        self.newline()
        self.expect_kind("INDENT")
        while self.kind() != "DEDENT":
            if not self.is_kw("scene"):
                self.fail("only scenes can go inside a sequence")
            self.scene()
        self.next()

    def line_opens_block(self):
        """True when the rest of this line is followed by an indented block."""
        k = 0
        while self.kind(k) not in ("NEWLINE", "EOF"):
            k += 1
        return self.kind(k + 1) == "INDENT"

    def scene(self):
        self.next()
        self.ident()
        if self.is_op("("):
            self.params()
        # one-line header: `scene s always`, `scene s once`, `scene s when COND [once]`
        if self.is_kw("always") or self.is_kw("once"):
            self.next()
        elif self.is_kw("when"):
            self.next()
            self.expr()
            if self.is_kw("once"):
                self.next()
        self.newline()
        self.expect_kind("INDENT")
        while True:
            self.check_not_used_as_name()
            if self.is_kw("always"):
                self.next()
                self.newline()
            elif self.is_kw("when"):
                self.next()
                self.expr()
                self.newline()
            elif self.is_kw("priority"):
                self.next()
                if self.is_op("-"):
                    self.next()
                self.expect_kind("INT")
                self.newline()
            elif self.is_kw("once"):
                self.next()
                self.newline()
            elif self.is_kw("unless") and not self.line_opens_block():
                self.next()
                self.expr()
                self.newline()
            elif self.is_kw("cooldown") and self.kind(1) == "INT":
                self.next()
                self.next()
                self.ident()
                self.newline()
            elif self.is_kw("takes") and self.kind(1) == "INT":
                self.next()
                self.next()
                self.ident()
                self.newline()
            elif self.is_kw("chance") and self.kind(1) == "PERCENT":
                self.next()
                self.next()
                self.newline()
            elif self.is_kw("tag") and self.kind(1) == "TEXT":
                self.next()
                self.next()
                while self.is_op(","):
                    self.next()
                    self.expect_kind("TEXT")
                self.newline()
            elif self.is_kw("whenever"):
                self.next()
                self.expr()
                self.newline()
            elif self.is_kw("on") and self.is_kw("event", 1):
                self.next()
                self.next()
                self.ident()
                self.newline()
            else:
                break
        while self.kind() != "DEDENT":
            self.stmt()
        self.next()

    def modifier(self):
        self.next()
        self.ident()
        self.newline()
        self.expect_kind("INDENT")
        while self.kind() != "DEDENT":
            if self.is_kw("priority"):
                self.next()
                if self.is_op("-"):
                    self.next()
                self.expect_kind("INT")
                self.newline()
            elif self.is_kw("while"):
                self.next()
                self.expr()
                self.each_clause()
                self.block()
            else:
                self.fail(f"a modifier needs `while ...`, found {self.describe()}")
        self.next()

    def each_clause(self):
        if self.is_op(","):
            self.next()
            self.expect_kw("for")
            self.expect_kw("each")
            self.ident()
            self.expect_kw("in")
            self.expr()

    def rule(self):
        self.next()
        self.ident()
        self.newline()
        self.expect_kind("INDENT")
        while self.kind() != "DEDENT":
            if self.is_kw("priority"):
                self.next()
                if self.is_op("-"):
                    self.next()
                self.expect_kind("INT")
                self.newline()
            elif self.is_kw("cooldown") and self.kind(1) == "INT":
                self.next()
                self.next()
                self.ident()
                self.newline()
            elif self.is_kw("every") or self.is_kw("on") or self.is_kw("whenever"):
                self.trigger()
            else:
                self.fail(f"a rule needs `every ...`, `on event ...` or `whenever ...`, found {self.describe()}")
        self.next()

    def trigger(self):
        if self.is_kw("every"):
            self.next()
            if self.kind() == "INT":
                self.next()
            self.ident()
            while self.is_op(","):
                self.next()
                if self.is_kw("chance") and self.kind(1) == "PERCENT":
                    self.next()
                    self.next()
                    continue
                self.expect_kw("for")
                self.expect_kw("each")
                self.ident()
                self.expect_kw("in")
                self.expr()
        elif self.is_kw("whenever"):
            self.next()
            self.expr()
            self.each_clause()
        else:
            self.next()
            self.expect_kw("event")
            self.ident()
            if self.is_op("("):
                self.next()
                while not self.is_op(")"):
                    self.ident()
                    if self.is_op(","):
                        self.next()
                self.next()
        self.block()

    # statements
    def block(self):
        self.newline()
        self.expect_kind("INDENT")
        while self.kind() != "DEDENT":
            self.stmt()
        self.next()

    def stmt(self):
        k, v = self.kind(), self.val()
        if k == "TEXT":
            self.text(v)
            self.next()
            return self.newline()
        if k != "NAME":
            self.fail(f"a statement cannot start with {self.describe()}")
        if v == "let":
            self.next()
            self.ident()
            self.expect_op("=")
            self.expr()
            return self.newline()
        self.check_not_used_as_name()
        if v in ("call", "fire"):
            self.next()
            self.scene_ref()
            if self.is_op("("):
                self.args()
            if v == "fire" and self.is_kw("after"):
                self.next()
                self.expect_kind("INT")
                self.ident()
            elif v == "fire" and self.is_kw("at"):
                self.next()
                self.ident()
                self.sum()
            return self.newline()
        if v == "after":
            self.next()
            self.expect_kind("INT")
            self.ident()
            return self.block()
        if v == "unless":
            self.next()
            self.expr()
            self.block()
            if self.is_kw("else"):
                self.next()
                self.block()
            return
        if v in ("repeat", "while"):
            self.next()
            self.expr()
            if v == "repeat" and self.is_kw("times"):
                self.next()
            return self.block()
        if v in ("stop", "skip"):
            self.next()
            return self.newline()
        if v == "todo":
            self.next()
            self.expect_kind("TEXT")
            return self.newline()
        if v in ("gain", "lose"):
            self.next()
            if self.kind() not in ("INT", "DOUBLE", "PERCENT"):
                self.fail(f"`{v}` needs an amount, for example `{v} 10 gold`")
            self.gain_tail()
            return self.newline()
        if v == "return":
            self.next()
            if self.kind() != "NEWLINE":
                self.expr()
            return self.newline()
        if v == "continue":
            self.next()
            return self.newline()
        if v == "finish_game":
            self.next()
            if self.kind() == "TEXT":
                self.text(self.val())
                self.next()
            return self.newline()
        if v == "force":
            self.next()
            self.expect_kw("next")
            self.scene_ref()
            if self.is_op("("):
                self.args()
            return self.newline()
        if v == "takes":
            self.next()
            self.expect_kind("INT")
            self.ident()
            return self.newline()
        if v == "first_time":
            self.next()
            self.block()
            if self.is_kw("else"):
                self.next()
                self.block()
            return
        if v == "if":
            return self.if_()
        if v == "for":
            self.next()
            self.expect_kw("each")
            self.ident()
            while self.is_op(","):
                self.next()
                self.ident()
            self.expect_kw("in")
            self.expr()
            if self.is_kw("where"):
                self.next()
                self.expr()
            return self.block()
        if v == "match":
            return self.match()
        if v == "image" and self.kind(1) == "TEXT":
            self.next()
            self.text(self.val())
            self.next()
            if self.is_kw("alt"):
                self.next()
                self.text(self.val())
                self.next()
            return self.newline()
        if v == "pause":
            self.next()
            if self.kind() == "TEXT":
                self.text(self.val())
                self.next()
            return self.newline()
        if v in ("hub", "choice"):
            return self.hub()
        if v in RESERVED:
            self.fail(f"`{v}` cannot start a statement here")
        # assignment or call expression
        e_is_call = self.postfix(True)
        if self.kind() == "NAME" and self.val() in ("gains", "loses"):
            self.next()
            self.gain_tail()
            return self.newline()
        if self.is_op(","):
            while self.is_op(","):
                self.next()
                self.postfix(True)
            self.expect_op("=")
            self.expr()
        elif self.kind() == "OP" and self.val() in ("=", "+=", "-=", "*=", "/="):
            self.next()
            self.expr()
            self.duration()
        elif not e_is_call:
            self.fail("this line is not a statement. Did you mean to assign a value with `=`?")
        self.newline()

    def duration(self):
        if self.is_kw("lasting"):
            self.next()
            self.expect_kind("INT")
            self.ident()
        elif self.is_kw("until"):
            self.next()
            self.expr()

    def gain_tail(self):
        if self.kind() in ("INT", "DOUBLE", "PERCENT"):
            self.sum()
            if self.is_kw("toward"):
                self.next()
                if self.kind() == "NAME" and self.val() in ("max", "min"):
                    self.next()
                else:
                    self.sum()
            if self.kind() == "NAME" and self.val() not in ("lasting", "until"):
                self.ident()
            self.duration()
        else:
            self.expr()

    def if_(self):
        self.next()
        self.expr()
        self.block()
        while self.is_kw("else"):
            self.next()
            if self.is_kw("if"):
                self.next()
                self.expr()
                self.block()
            else:
                self.block()
                break

    def match(self):
        self.next()
        self.expr()
        self.newline()
        self.expect_kind("INDENT")
        while self.kind() != "DEDENT":
            if self.is_kw("else"):
                self.next()
                self.block()
            else:
                self.expr()
                while self.is_op(","):
                    self.next()
                    self.expr()
                self.block()
        self.next()

    def hub(self):
        word = self.val()
        self.next()
        if self.is_kw("once"):
            self.next()
            self.expect_kw("each")
        self.newline()
        self.expect_kind("INDENT")
        if self.kind() == "DEDENT":
            self.fail(f"a {word} needs at least one option")
        n_options = 0
        while self.kind() != "DEDENT":
            if self.is_kw("else"):
                self.next()
                self.newline()
                self.expect_kind("INDENT")
                while self.kind() != "DEDENT":
                    self.stmt()
                self.next()
                if self.kind() != "DEDENT":
                    self.fail("`else` must be the last option")
                if not n_options:
                    self.fail(f"`else` needs at least one option above it in the {word}")
                break
            n_options += 1
            if self.is_kw("for"):
                self.next()
                self.expect_kw("each")
                self.ident()
                while self.is_op(","):
                    self.next()
                    self.ident()
                self.expect_kw("in")
                self.expr()
                if self.is_kw("where"):
                    self.next()
                    self.expr()
                self.newline()
                self.expect_kind("INDENT")
                if self.kind() == "DEDENT":
                    self.fail("`for each` in a hub needs at least one option under it")
                while self.kind() != "DEDENT":
                    self.hub_option()
                self.next()
            else:
                self.hub_option()
        self.next()

    def hub_option(self):
        if self.kind() != "TEXT":
            self.fail(f"a hub option starts with quoted text or `for each`, found {self.describe()}")
        self.text(self.val())
        self.next()
        if self.is_kw("as"):
            self.next()
            self.ident()
        if self.is_kw("if") or self.is_kw("unless"):
            self.next()
            self.expr()
        if self.is_kw("needs"):
            self.next()
            self.expr()
        if self.is_kw("once"):
            self.next()
            if self.is_kw("greyed"):
                self.next()
        self.newline()
        self.expect_kind("INDENT")
        if self.is_kw("hint") and self.kind(1) == "TEXT":     # optional flavour line
            self.next()
            self.text(self.val())
            self.next()
            self.newline()
        while self.kind() != "DEDENT":
            self.stmt()
        self.next()

    # expressions
    def expr(self):
        self.or_()
        while self.is_op("??"):
            self.next()
            self.or_()
        if self.is_kw("if"):
            self.next()
            self.or_()
            self.expect_kw("else")
            self.expr()

    def or_(self):
        self.and_()
        while self.is_kw("or"):
            self.next()
            self.and_()

    def and_(self):
        self.not_()
        while self.is_kw("and"):
            self.next()
            self.not_()

    def not_(self):
        if self.is_kw("not"):
            self.next()
            return self.not_()
        self.comparison()

    def span(self):
        self.sum()
        if self.is_op(".."):
            self.next()
            self.sum()

    def comparison(self):
        self.span()
        if self.kind() == "OP" and self.val() in ("==", "!=", "<", "<=", ">", ">="):
            self.next()
            self.span()
        elif self.is_kw("in"):
            self.next()
            self.span()
        elif self.is_kw("not") and self.is_kw("in", 1):
            self.next()
            self.next()
            self.span()
        if self.kind() == "OP" and self.val() in ("==", "!=", "<", "<=", ">", ">="):
            self.fail("comparisons cannot be chained; use `and` (for example `1 < x and x < 5`)")

    def sum(self):
        self.term()
        while self.kind() == "OP" and self.val() in ("+", "-"):
            self.next()
            self.term()

    def term(self):
        self.unary()
        while self.kind() == "OP" and self.val() in ("*", "/", "%"):
            self.next()
            self.unary()

    def unary(self):
        if self.is_op("-"):
            self.next()
            return self.unary()
        self.postfix(False)

    def postfix(self, as_statement):
        """Parse a primary with .field [index] (call) suffixes.
        Returns True if the final suffix was a call."""
        self.primary(as_statement)
        last_call = False
        while True:
            if self.is_op("."):
                self.next()
                self.ident()
                last_call = False
            elif self.is_op("["):
                self.next()
                if self.is_op(":"):
                    self.next()
                    if not self.is_op("]"):
                        self.expr()
                else:
                    self.expr()
                    if self.is_op(":"):
                        self.next()
                        if not self.is_op("]"):
                            self.expr()
                    else:
                        while self.is_op(","):
                            self.next()
                            self.expr()
                self.expect_op("]")
                last_call = False
            elif self.is_op("("):
                self.args()
                last_call = True
            else:
                return last_call

    def primary(self, as_statement):
        k, v = self.kind(), self.val()
        if k in ("INT", "DOUBLE"):
            self.next()
        elif k == "PERCENT":
            self.next()
            if self.is_kw("of"):
                self.next()
                self.postfix(False)
        elif k == "TEXT":
            self.text(v)
            self.next()
        elif k == "NAME" and v in ("true", "false"):
            self.next()
        elif k == "NAME":
            self.ident()
        elif self.is_op("("):
            self.next()
            if self.is_op(")"):
                self.next()
            else:
                self.expr()
                if self.is_op(","):
                    while self.is_op(","):
                        self.next()
                        if self.is_op(")"):
                            break
                        self.expr()
                self.expect_op(")")
        elif self.is_op("["):
            self.next()
            first = True
            while not self.is_op("]"):
                self.expr()
                if first and self.is_kw("for"):
                    self.comp_tail()
                    break
                first = False
                if self.is_op(","):
                    self.next()
                elif not self.is_op("]"):
                    self.fail(f"expected `,` or `]` here, found {self.describe()}")
            self.next()
        elif self.is_op("{"):
            self.next()
            if not self.is_op("}"):
                self.expr()
                is_map = self.is_op(":")
                while True:
                    if is_map:
                        if not self.is_op(":"):
                            self.fail("a map needs `key: value` for every item; a set has only values")
                        self.next()
                        self.expr()
                    elif self.is_op(":"):
                        self.fail("a map needs `key: value` for every item; a set has only values")
                    if self.is_op(","):
                        self.next()
                        if self.is_op("}"):
                            break
                        self.expr()
                    else:
                        break
            self.expect_op("}")
        else:
            self.fail(f"expected a value here, found {self.describe()}")

    def comp_tail(self):
        self.expect_kw("for")
        self.ident()
        self.expect_kw("in")
        self.or_()
        if self.is_kw("where"):
            self.next()
            self.expr()

    def args(self):
        self.expect_op("(")
        while not self.is_op(")"):
            if self.kind() == "NAME" and self.is_op("=", 1):
                self.next()
                self.next()
            is_query_shape = self.kind() == "NAME" and self.is_kw("in", 1)
            self.expr()
            if self.is_kw("where") or self.is_kw("by"):
                if not is_query_shape:
                    self.fail("a query reads like `n in Npc where n.mood < 20` or `n in Npc by n.mood`")
                if self.is_kw("where"):
                    self.next()
                    self.expr()
                if self.is_kw("by"):
                    self.next()
                    self.expr()
            elif self.is_kw("for"):
                self.comp_tail()
            if self.is_op(","):
                self.next()
            elif not self.is_op(")"):
                self.fail(f"expected `,` or `)` here, found {self.describe()}")
        self.next()

    # text with {interpolation}
    def text(self, s):
        line = self.line()
        sub_parse_text(s, line)


def split_top(s, ch):
    """Split s on ch at brace depth 0, honouring backslash escapes and
    skipping over nested quoted text."""
    parts, depth, cur, i = [], 0, [], 0
    while i < len(s):
        c = s[i]
        if c == "\\":
            cur.append(s[i:i + 2])
            i += 2
            continue
        if c == '"':
            k = scan_string(s, i + 1, 0)
            cur.append(s[i:k + 1])
            i = k + 1
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        if c == ch and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(c)
        i += 1
    parts.append("".join(cur))
    return parts


def parse_expr_string(s, line):
    toks, _ = lex_line(s.strip(), line, 0)
    toks = [(k, v, line) for k, v, _ in toks] + [("NEWLINE", "", line), ("EOF", "", line)]
    p = Parser(toks)
    p.expr()
    if p.kind() != "NEWLINE":
        raise LeyError(f"unexpected {p.describe()} inside {{ }}", line)


def sub_parse_text(s, line):
    i = 0
    while i < len(s):
        c = s[i]
        if c == "\\":
            if s[i + 1:i + 2] not in ('"', "\\", "n", "{", "}", "|"):
                raise LeyError(f"unknown escape `\\{s[i+1:i+2]}`", line)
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
            interpolation(s[i + 1:j - 1], line)
            i = j
        elif c == "}":
            raise LeyError("a `}` in this text has no matching `{` (write `\\}` for a literal brace)", line)
        else:
            i += 1


def cond_part(p, line, first):
    """`if cond: text` (first) or `else if cond: text` (later)."""
    body = p[3:] if first else p[8:]
    head = split_top(body, ":")
    if len(head) < 2:
        raise LeyError("`{if ...}` needs a `:` after the condition", line)
    parse_expr_string(head[0], line)
    sub_parse_text(":".join(head[1:]), line)


def interpolation(body, line):
    b = body.strip()
    if b.startswith("if "):
        parts = split_top(b, "|")
        cond_part(parts[0], line, True)
        for k, p in enumerate(parts[1:], 1):
            if p.startswith("else if "):
                cond_part(p, line, False)
            elif k == len(parts) - 1:
                sub_parse_text(p, line)
            else:
                raise LeyError("in `{if ...}`, only the last alternative may be a plain text", line)
        return
    for word in ("bold", "italic", "once"):
        if b.startswith(word + ":"):
            sub_parse_text(b[len(word) + 1:].lstrip(" "), line)
            return
    if b.startswith("link:"):
        pieces = split_top(b[5:], "|")
        if len(pieces) != 2:
            raise LeyError("`{link: words | https://address}` needs the words and the address, split by `|`", line)
        sub_parse_text(pieces[0].strip(), line)
        sub_parse_text(pieces[1].strip(), line)
        return
    if b.startswith("option "):
        head = split_top(b[7:], ":")
        if len(head) >= 2:
            alts = split_top(":".join(head[1:]), "|")
            if len(alts) < 2:
                raise LeyError("`{option n: a|b|c}` needs at least two alternatives", line)
            parse_expr_string(head[0], line)
            for a in alts:
                sub_parse_text(a, line)
            return
    for mode in ("cycle", "stick"):
        if b.startswith(mode + ":"):
            b = b[len(mode) + 1:]
            parts = split_top(b, "|")
            if len(parts) < 2:
                raise LeyError(f"`{{{mode}: ...}}` needs at least two alternatives", line)
            for a in parts:
                sub_parse_text(a, line)
            return
    parts = split_top(b, "|")
    if len(parts) >= 2:
        for a in parts:
            sub_parse_text(a, line)
    else:
        parse_expr_string(b, line)


def check(src):
    Parser(tokenize(src)).file()


# ------------------------------------------------------------ self test
GOOD = {
"after statement": 'scene s\n  after 3 days\n    gold += 1\n',
"fire after and at": 'scene s\n  fire plague after 3 days\n  fire storm at day 10\n  fire x(1) after 2 ticks\n',
"lasting and until": 'scene s\n  speed -= 2 lasting 3 days\n  luck += 10% until night\n  ann.mood += 5 lasting 1 day\n',
"gains and loses": 'scene s\n  ann gains 10 gold\n  ann loses 10% mood\n  gold gains 5\n  gain 5 gold\n  lose 2 hp\n  ann gains Armed\n  items gains "sword"\n',
"repeat while stop skip": 'scene s\n  repeat 3 times\n    skip\n  repeat n\n    stop\n  while x < 3\n    x += 1\n',
"unless": 'scene s\n  unless gold > 5\n  unless day > 3\n    "poor"\n  else\n    "ok"\n',
"unless hub option": 'scene s\n  hub\n    "Go" unless sick\n      return\n',
"scene cooldown chance tag": 'scene s\n  when true\n  cooldown 3 days\n  chance 30%\n  tag "a", "b"\n  "x"\n',
"rule cooldown and chance": 'rule r\n  cooldown 2 days\n  every day, chance 10%\n    gold += 1\n',
"queries": 'scene s\n  a = count(n in Npc where n.mood < 20)\n  b = max(n in Npc by n.mood)\n  c = sorted(n in Npc where n.ok by n.mood, reverse=true)\n  d = [n.name for n in Npc where n.mood < 5]\n  e = sum(n.mood for n in Npc)\n',
"for each where": 'scene s\n  for each n in Npc where n.mood < 20\n    "x"\n',
"ranges ternary coalesce": 'scene s\n  for each i in 1..5\n    x = a if i in 2..4 else b\n  y = z ?? 0\n',
"todo": 'scene s\n  todo "write this"\n',
"entity with fields": 'entity Npc\n  name: text\n  hunger: int = 0\n  trust: int[0..100] = 50\n',
"typed instance": 'barkeep: Npc = Npc(name="Maren", trust=40)\n',
"enum": 'enum Place = tavern | street | market\n',
"double and bool": 'price: double = 2.5\nmet_king: bool = false\nratio: double[0.0..1.0] = 0.5\n',
"negative range": 'temp: int[-10..40] = 15\n',
"list and map": 'items = ["sword", "torch", "rope"]\nprices = {"sword": 10, "torch": 2}\n',
"is and has": 'entity Guard is Npc\n  alertness: int = 5\nentity Wolf has Hungry, Mortal\nentity Barkeep is Npc has Hungry\n',
"trait": 'trait Hungry\n  hunger: int = 0\n  every day\n    hunger += 1\n',
"trait requires": 'trait Merchant\n  requires gold: int\n  requires fn price_of(item) -> int\n',
"fn": 'fn heal(who, amount)\n  who.hp = min(who.hp + amount, who.max_hp)\n\nfn adjust(who: Npc, amount: int) -> int\n  who.trust = clamp(who.trust + amount, 0, 100)\n  return who.trust\n',
"event rule": 'event faction_attacked(attacker, victim)\nrule betrayal\n  on event faction_attacked(attacker, victim)\n    for each ally in victim.allies\n      ally.trust -= 20\n  priority 3\n',
"tick rule": 'rule r\n  every 3 days, for each p in Npc\n    if p.hunger > 6\n      p.trust -= 2\n    else if p.hunger > 3\n      p.trust -= 1\n    else\n      p.trust += 1\n',
"sequence": 'sequence prologue\n  scene wake_up\n    "You wake to the smell of smoke."\n  scene find_door\n    "The door is warm to the touch."\n',
"scene one-line headers": 'scene a once\n  "x"\nscene b always\n  "y"\nscene c(n) when n > 1 once\n  "z"\nscene d\n  always\n  "w"\n',
"scene clauses": 'scene s\n  when a and not b or c\n  priority 5\n  once\n  takes 3 ticks\n  "hi"\n',
"scene params": 'scene greet(who: Npc)\n  "Hello, {who.name}."\n  return\n',
"percentages": 'scene s\n  when chance(30%)\n  gold -= 10%\n  gold += 25% of base\n  gold = 50% of (a + b)\n  "{gold}%"\n  continue\n',
"modulo still works": 'x = 7 % 3\ny = 10%3\nz = x % y\n',
"grammar": 'grammar g\n  start = "a {b}" | "c"\n  b = "x"\n',
"grammar weights": 'grammar g\n  start = "a" 70% | "b"\n',
"let local": 'scene s\n  let x = 3\n  x += 1\n',
"hub needs once": 'scene s\n  hub\n    "Open" if x > 1 needs "key" in bag once\n      return\n    "Leave"\n      return\n',
"hub for each": 'scene s\n  hub\n    for each d in District where d.open\n      "{d.name}" if d.wealth > 1 needs d.wealth > 3 once\n        you.district = d\n        return\n    "Leave"\n      return\n',
"player declaration": 'entity Hero\n  name: text\n\nplayer Hero\n  name = "You"\n',
"choice block": 'scene s\n  choice\n    "a" once greyed\n      gold += 1\n    "b" needs gold > 1\n      gold += 2\n    else\n      gold += 3\n  "after"\n',
"hub once each": 'scene s\n  hub once each\n    "a"\n      return\n',
"hub hint": 'scene s\n  hub\n    "Rest"\n      hint "A cold bed, but a bed."\n      takes 1 days\n    "Leave"\n      return\n',
"whenever rule": 'rule dies\n  whenever p.hp <= 0, for each p in Npc\n    fire died(p)\n',
"whenever scene": 'scene s\n  whenever gold <= 0\n  priority 5\n  "broke"\n  continue\nscene t(who)\n  on event died\n  "x"\n  continue\n',
"modifier": 'modifier cold\n  priority 1\n  while winter, for each p in Npc\n    p.hunger += 2\n    p.mood -= 10%\n  while gold < 0\n    price = 5\n',
"hub and takes": 'scene s\n  hub\n    "Rest" if gold >= 2\n      takes 8 ticks\n      gold -= 2\n    "Search"\n      takes 2 days\n    "Leave"\n      return\n',
"match": 'scene s\n  match mood\n    "angry", "furious"\n      "No."\n    "calm"\n      "Yes."\n    else\n      "Maybe."\n',
"force fire finish": 'scene s\n  force next secret_ending\n  fire faction_attacked(a, b)\n  call greet(barkeep)\n  finish_game "The Long Road"\n',
"inline text": 'scene s\n  "The door is {open|closed|ajar}."\n  "{if hungry: She frowns.|She smiles.}"\n  "{cycle: one|two|three}"\n  "Hello, {name}. You have {gold + 1} gold."\n  "Escaped \\{ brace \\} and \\"quote\\"."\n',
"nested quotes in text": 'scene s\n  "{if mood == "angry": He glares.|He nods.}"\n  "She said {"hi" + name}."\n',
"else if chain in text": 'scene s\n  "{if hungry: She frowns.|else if tired: She yawns.|She smiles.}"\n',
"text operators": 'scene s\n  line = "ab" * 3 + name\n  if "sword" in line and "x" not in line\n    "ok"\n',
"first_time block": 'scene s\n  first_time\n    "You have never been here."\n  else\n    "Back again."\n  "Rain."\n',
"relations": 'relation trust: int[0..100] = 50 between Npc and Npc\nrelation friends: bool = false between Npc and Npc symmetric\nscene s\n  trust[barkeep, guard] += 5\n  if trust[a, b] > 10 and friends[a, b]\n    "ok"\n',
"set type": 'visited: set[text] = set()\nitems: list[text] = []\nlookup: map[text, int] = {}\n',
"all collection types": 'a: list[int] = [1, 2]\nb: set[text] = {"x", "y"}\nc: map[text, int] = {"a": 1}\nd: stack[int] = stack()\ne: queue[text] = queue()\nf: deque[int] = deque()\ng: pqueue[text] = pqueue()\nh: counter[text] = counter()\ni: grid[int] = grid(5, 5, 0)\nj: (int, text) = (1, "a")\nk: set[text] = set()\nm: map[text, int] = {}\n',
"record": 'record Point\n  x: int\n  y: int = 0\n',
"methods": 'scene s\n  jobs.push("a")\n  q.enqueue(1)\n  x = q.dequeue()\n  heap.push("a", 3)\n  counts.add("x", 2)\n  cell = g[2, 3]\n',
"slices and tuples": 'scene s\n  firsts = xs[1:3]\n  tail = xs[2:]\n  head = xs[:2]\n  name, age = pair\n  for each key, value in m.items()\n    "{key}: {value}"\n  t = (1, 2,)\n  e = ()\n',
"membership": 'scene s\n  if "sword" in items and "axe" not in items\n    "ok"\n',
"continuation": 'x = [1,\n  2,\n  3]\n',
"comments and blanks": '# note\n\nx = 1   # trailing\n\n',
"import": 'import combat.rules as cr\nimport map\n',
}

BAD = {
"grammar needs a rule": ('grammar g\n', "expected"),
"grammar rule needs text": ('grammar g\n  start = 5\n', "quoted text"),
"let needs a value": ('scene s\n  let x\n', "expected"),
"needs needs a condition": ('scene s\n  hub\n    "Open" needs\n      return\n', "expected"),
"after needs a unit": ('scene s\n  after 3\n    gold += 1\n', "expected"),
"lasting needs a number": ('scene s\n  x -= 1 lasting days\n', "expected"),
"repeat needs a block": ('scene s\n  repeat 3 times\n', "expected"),
"todo needs text": ('scene s\n  todo\n', "expected"),
"gains needs something": ('scene s\n  ann gains\n', "expected"),
"after is reserved": ('after = 3\n', "reserved"),
"stop is reserved": ('scene s\n  stop = 3\n', "reserved"),
"ternary needs else": ('scene s\n  x = a if b\n', "else"),
"cooldown needs number": ('scene s\n  when true\n  cooldown days\n  "x"\n', "cannot start a statement"),
"tab indent": ('entity Npc\n\tname: text\n', "tabs"),
"odd indent": ('scene s\n   "x"\n', "multiple of 2"),
"deep indent": ('scene s\n      "x"\n', "exactly 2"),
"reserved name": ('scene = 3\n', "reserved"),
"reserved var in scene": ('scene s\n  once = 3\n', "reserved"),
"missing quote": ('scene s\n  "oops\n', "closing quote"),
"missing value": ('x =\n', "expected a value"),
"bare expr statement": ('scene s\n  gold\n', "not a statement"),
"chained comparison": ('scene s\n  if 1 < x < 5\n    "a"\n', "chained"),
"unclosed brace in text": ('scene s\n  "Hello {name"\n', "closing quote"),
"stray close brace": ('scene s\n  "oops }"\n', "no matching"),
"empty hub": ('scene s\n  hub\n  "x"\n', "expected"),
"else not last": ('scene s\n  choice\n    "a"\n      return\n    else\n      return\n    "b"\n      return\n', "last option"),
"else alone": ('scene s\n  choice\n    else\n      return\n', "at least one option"),
"hub non-text": ('scene s\n  hub\n    gold\n', "quoted text"),
"hub for each empty": ('scene s\n  hub\n    for each d in District\n    "x"\n', "indent"),
"requires outside trait": ('entity E\n  requires x: int\n', "only be used inside a trait"),
"rule without trigger": ('rule r\n  priority 1\n  "x"\n', "needs `every"),
"force without next": ('scene s\n  force x\n', "expected `next`"),
"unknown escape": ('scene s\n  "bad \\q"\n', "unknown escape"),
"plain text mid chain": ('scene s\n  "{if a: x|oops|else if b: y}"\n', "only the last"),
"relation as a name": ('relation = 3\n', "reserved"),
"relation missing between": ('relation trust: int = 50\n', "expected `between`"),
"mixed map and set": ('x = {1: 2, 3}\n', "key: value"),
"record as a name": ('record = 1\n', "reserved"),
"empty record": ('record P\n', "expected indent"),
"unclosed tuple": ('x = (1, 2\n', "never closed"),
"first_time name": ('scene s\n  first_time = 3\n', "reserved"),
"if without colon": ('scene s\n  "{if x a|b}"\n', "needs a `:`"),
"dedent mismatch": ('scene s\n    "x"\n  "y"\n', "exactly 2"),
}


def selftest():
    failed = 0
    for name, src in GOOD.items():
        try:
            check(src)
        except LeyError as e:
            failed += 1
            print(f"FAIL (should parse) {name}: {e}")
    for name, (src, frag) in BAD.items():
        try:
            check(src)
            failed += 1
            print(f"FAIL (should be rejected) {name}")
        except LeyError as e:
            if frag not in str(e):
                failed += 1
                print(f"FAIL (wrong message) {name}: {e}  [wanted '{frag}']")
    total = len(GOOD) + len(BAD)
    print(f"selftest: {total - failed}/{total} passed")
    return failed


def main(argv):
    if argv == ["--selftest"]:
        return 1 if selftest() else 0
    status = 0
    for path in argv:
        try:
            check(sys.stdin.read() if path == "-" else open(path, encoding="utf-8").read())
            print(f"ok    {path}")
        except LeyError as e:
            status = 1
            print(f"error {path}: {e}")
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
