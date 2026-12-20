# Ley: Formal Grammar (Draft v0.1)

Status: first draft, with the nine rules in §12 confirmed by the project owner. Every production here is checked against the example files and a test list by a small reference parser (`tools/check_grammar.py`, see §13). It is not final until the open items in §12 are settled.

This document is for people building tools (compiler, formatter, editor support). Story authors do not need it; the [spec](SPEC.md) and [README](README.md) are written for them.

---

## 1. Notation

```
a b        a followed by b
a | b      a or b
( ... )    grouping
a?         optional
a*         zero or more
a+         one or more
"word"     the exact word or symbol
NAME       a token class (defined in §2)
```

Three layout tokens are produced by the lexer and used like any other token: `NEWLINE`, `INDENT`, `DEDENT` (§2.1).

## 2. Lexical structure

Source files are UTF-8 text, extension `.ley`. Line endings may be `\n` or `\r\n`.

### 2.1 Layout (indentation)

- A **block** is a `NEWLINE` followed by `INDENT`, one or more statements, then `DEDENT`.
- Indentation uses **spaces only, exactly 2 per level**. A tab in indentation is an error (the formatter converts tabs to 2 spaces). An indent that is not a multiple of 2, or that jumps more than one level, is an error.
- A **logical line** ends with `NEWLINE`. Inside `( )`, `[ ]` or `{ }` outside text, newlines are ignored, so a long list can continue over several lines.
- Blank lines and lines containing only a comment are ignored for layout.

### 2.2 Comments

`#` starts a comment that runs to the end of the line. It can follow code on the same line (`gold -= 2   # a drink`). A `#` inside quoted text is just a character.

### 2.3 Names

```
NAME     = (letter | "_") (letter | digit | "_")*
```

Names are case-sensitive. A **reserved word** (§11) cannot be used as a name. Convention, enforced by the linter and not by the grammar: kinds of thing start with a capital (`Npc`, `Place`), individual things and variables do not (`barkeep`, `gold`).

### 2.4 Numbers

```
INT      = digit+
DOUBLE   = digit+ "." digit+
```

A `.` after digits makes a `DOUBLE` only when a digit follows it, so `0..100` is `INT` `..` `INT`. A leading minus sign is the unary operator, not part of the number.

### 2.5 Text

```
TEXT     = '"' text_part* '"'
text_part = character | escape | interpolation
escape   = "\" ( '"' | "\" | "n" | "{" | "}" | "|" )
```

Text cannot contain a raw line break; use `\n`. Text may contain `{ }` interpolations (§9). Inside `{ }`, a quoted text may appear without escaping, as in Python f-strings: `"She said {"hi" + name}."`.

### 2.6 Symbols

```
==  !=  <=  >=  +=  -=  *=  /=  ->  ..
+  -  *  /  %  <  >  =  (  )  [  ]  {  }  ,  .  :  |
```

## 3. Files and top-level declarations

```
file          = top_item*
top_item      = import | enum_decl | event_decl | entity_decl | trait_decl
              | instance_decl | var_decl | fn_decl | scene_decl
              | sequence_decl | rule_decl | relation_decl | record_decl | modifier_decl

import        = "import" NAME ("." NAME)* ("as" NAME)? NEWLINE
enum_decl     = "enum" NAME "=" NAME ("|" NAME)* NEWLINE
event_decl    = "event" NAME params? NEWLINE
record_decl   = "record" NAME NEWLINE INDENT (NAME ":" type ("=" expr)? NEWLINE)+ DEDENT
relation_decl = "relation" NAME ":" type ("=" expr)? "between" NAME "and" NAME "symmetric"? NEWLINE
var_decl      = NAME (":" type)? "=" expr NEWLINE
```

All `.ley` files in a project folder form **one shared namespace**: a name declared in `world.ley` can be used in `tavern.ley` with no `import`. `import` is for libraries and other folders.

### 3.1 Entities, instances, traits

```
entity_decl   = "entity" NAME ("is" NAME)? ("has" NAME ("," NAME)*)? NEWLINE
                (INDENT member* DEDENT)?
trait_decl    = "trait" NAME NEWLINE INDENT trait_member+ DEDENT
member        = field | fn_decl | trigger_block
trait_member  = member | requires
field         = NAME (":" type)? ("=" expr)? NEWLINE
requires      = "requires" ( NAME ":" type
                           | "fn" NAME params ("->" type)? ) NEWLINE

instance_decl = NAME NAME NEWLINE (INDENT (NAME "=" expr NEWLINE)+ DEDENT)?
```

An **instance** is one specific thing: `Npc barkeep`, then its starting values indented below. It is told apart from a variable by having two names and no `=`. A typed alternative is `barkeep: Npc = Npc(name="Maren")`. `player Hero` declares the one player character, which is always called `player` (it is the same as `Hero player`).

An `every` or `on event` block inside an entity or trait applies to each thing of that kind (§5).

### 3.2 Functions

```
fn_decl       = "fn" NAME params ("->" type)? block
params        = "(" (param ("," param)* ","?)? ")"
param         = NAME (":" type)?
```

## 4. Scenes

```
scene_decl    = "scene" NAME params? scene_head? NEWLINE INDENT scene_clause* statement* DEDENT
scene_head    = "always" | "once" | "when" expr ("once")?     # same words as the clauses, on the scene line
scene_clause  = "always" NEWLINE
              | "when" expr NEWLINE
              | "priority" INT NEWLINE
              | "once" NEWLINE
              | "whenever" expr NEWLINE
              | "on" "event" NAME NEWLINE
              | "unless" expr NEWLINE                 # no indented block under it (see notes)
              | "cooldown" INT NAME NEWLINE
              | "chance" PERCENT NEWLINE
              | "tag" TEXT ("," TEXT)* NEWLINE
              | takes
takes         = "takes" INT NAME NEWLINE

sequence_decl = "sequence" NAME NEWLINE INDENT scene_decl+ DEDENT
```

- `always` means "eligible every time" and replaces `when true`. A scene whose only trigger is `once` (no `when`, `whenever` or `on event`) is eligible as soon as it can be, one time. Both are the same as `when true` (plus `once`). The head words and the clause lines mean the same thing and can be mixed. `always` together with any other trigger is an error. Inside a `sequence` a bare `once` adds nothing, because the sequence already orders the scenes.
- Clauses come first, in any order, then the body. Each clause may appear at most once (checked after parsing).
- `takes 3 ticks` and `takes 2 days`: the `NAME` is a time unit, checked against `ley.toml`. `tick`, `ticks`, and a trailing plural `s` are accepted for every unit.
- A scene with parameters is run with `call name(args)`.
- `unless <expr>` as a scene clause means "and not". It is a clause only when **no indented block follows it**; with a block under it, it is the `unless` statement (§6). One rule, decided by the next line.
- `cooldown 3 days` stops the scene being picked again until that much time has passed since it last played. `chance 40%` makes an otherwise eligible scene eligible only that share of the time. A scene may have several `tag`s; a tag is plain text.
- A scene has `when` **or** one of `whenever` / `on event`, never both (checked after parsing). `on event name` passes the event's details to the scene's parameters, in order.

## 5. Rules

```
rule_decl     = "rule" NAME NEWLINE INDENT (trigger_block | priority_line)+ DEDENT
priority_line = "priority" INT NEWLINE
trigger_block = every_block | on_block | whenever_block
whenever_block = "whenever" expr ("," "for" "each" NAME "in" expr)? block
every_block   = "every" INT? NAME ("," "for" "each" NAME "in" expr)? block
on_block      = "on" "event" NAME ("(" (NAME ("," NAME)* ","?)? ")")? block
```

- `every day`, `every 3 days`, `every tick`: the optional `INT` and the unit `NAME` are checked against `ley.toml`.
- `, for each x in Type` runs the block once for everything of that kind, with `x` standing for the one being worked on.
- `on event name(a, b)` names the details the event carries.
- A rule needs at least one trigger block.
- `whenever COND` fires when `COND` turns from false to true, checked at every settle point (SPEC 6.4).

## 5b. Modifiers

```
modifier_decl = "modifier" NAME NEWLINE INDENT (priority_line | while_block)+ DEDENT
while_block   = "while" expr ("," "for" "each" NAME "in" expr)? NEWLINE INDENT change+ DEDENT
change        = target ("=" | "+=" | "-=" | "*=" | "/=") expr NEWLINE
```

- Only changes are allowed in the block, and the target must be a variable or a field (`p.speed`, `price`).
- A percentage value (`-= 50%`) takes that share of the value so far (SPEC 6.4).

## 6. Statements

```
block         = NEWLINE INDENT statement+ DEDENT
statement     = narration | assignment | pause_stmt | call_stmt | fire_stmt | return_stmt
              | continue_stmt | finish_stmt | force_stmt | takes | if_stmt
              | unless_stmt | for_stmt | repeat_stmt | while_stmt | stop_stmt | skip_stmt
              | after_stmt | gain_stmt | todo_stmt
              | match_stmt | hub_stmt | first_time_stmt | expr_stmt

narration     = TEXT NEWLINE
assignment    = target assign_op expr duration? NEWLINE
duration      = "lasting" INT NAME | "until" expr
              | target ("," target)+ "=" expr NEWLINE      # unpacking
target        = NAME ("." NAME | "[" expr "]")*
assign_op     = "=" | "+=" | "-=" | "*=" | "/="
call_stmt     = "call" NAME args? NEWLINE
pause_stmt    = "pause" TEXT? NEWLINE     # a one-option choice; the button says "Next" unless you give text
param         = NAME (":" type)? ("=" expr)?      # defaults go last
fire_stmt     = "fire" NAME args? ("after" INT NAME | "at" NAME sum)? NEWLINE
after_stmt    = "after" INT NAME block
unless_stmt   = "unless" expr block ("else" block)?
repeat_stmt   = "repeat" expr "times"? block
while_stmt    = "while" expr block
stop_stmt     = "stop" NEWLINE
skip_stmt     = "skip" NEWLINE
todo_stmt     = "todo" TEXT NEWLINE
gain_stmt     = target ("gains" | "loses") gain_what NEWLINE
              | ("gain" | "lose") gain_what NEWLINE
gain_what     = (INT | DOUBLE | PERCENT) NAME? duration? | expr
return_stmt   = "return" expr? NEWLINE
continue_stmt = "continue" NEWLINE
finish_stmt   = "finish_game" TEXT? NEWLINE
force_stmt    = "force" "next" NAME args? NEWLINE
expr_stmt     = call_expr NEWLINE
args          = "(" (arg ("," arg)* ","?)? ")"
arg           = (NAME "=")? expr query_tail?
query_tail    = ("where" expr)? ("by" expr)?                 # n in Npc where n.mood < 20 by n.mood
                | "for" NAME "in" or_expr ("where" expr)?    # n.mood for n in Npc where ...

if_stmt       = "if" expr block ("else" "if" expr block)* ("else" block)?
for_stmt      = "for" "each" NAME ("," NAME)* "in" expr ("where" expr)? block
match_stmt    = "match" expr NEWLINE INDENT match_arm+ else_arm? DEDENT
match_arm     = expr ("," expr)* block
else_arm      = "else" block

first_time_stmt = "first_time" block ("else" block)?
hub_stmt      = ("hub" ["once" "each"] | "choice") NEWLINE INDENT hub_option+ else_option? DEDENT
else_option   = "else" block          # runs only when no option can be picked; must be last
hub_option    = TEXT ("as" NAME)? (("if" | "unless") expr)? ("needs" expr)? ("once" ["greyed"])? block
              | "for" "each" NAME ("," NAME)* "in" expr ("where" expr)? NEWLINE INDENT hub_option+ DEDENT
```

Notes:

- A `TEXT` on its own line is **narration**. Inside a `hub`, a `TEXT` begins an **option** and must be followed by a block.
- Every hub option needs at least one line of body. An option that should do nothing visible can show a line of text or use `continue`.
- `return` inside a scene ends the scene and takes no value. Inside a `fn` it may carry a value. This is checked after parsing.
- `takes` may appear as the first line of a hub option's block, to give that choice a time cost.
- `grammar NAME` then an indented block of rules `RULE = "text" | "text" ...`. Each text may be followed by a percentage (`"a" 70% | "b"`). It needs a rule called `start`. `grammar` is reserved (SPEC decision 71).
- `let NAME = EXPR` is a statement that makes a local value (see SPEC decision 69). `let` is reserved.
- A hub option's first line is `"text" [if COND | unless COND] [needs COND] [once]`. `if` hides the option when false. `needs` shows it but locks it: it cannot be picked, and the interactive prompt lists it as `(locked) text  [needs key]` (the reason is `needs X` for `"X" in collection`, otherwise `locked`). `once` hides the option for good after it has been picked. If no option can be picked (all hidden, locked or used up) the game stops with a "player is stuck" error. `needs` and `once` are only keywords in that position, so they are still free as names elsewhere.
- A hub option may start with `hint "text"` (before any other line, `takes` after it). It is extra flavour shown with the option, under its label, before the player picks. The text may use `{ }` like any other text. `hint` is an ordinary word everywhere else.
- A `%` glued to a number, with no value straight after it, is a **percentage**: `25%` is the number 0.25. `25% of x` is a quarter of `x`. Spaces make it the remainder operator instead (`x % 3`), and so does a digit straight after (`7%3`). `of` is an ordinary word everywhere else.
- `x -= 10%` and `x += 10%` change `x` by a percentage **of its current value**. `x -= 10` is a flat amount. A whole-number variable is rounded to the nearest whole number afterwards.
- `first_time` runs its block only the first time the game reaches that exact spot, and the optional `else` runs every other time. The game keeps the hidden flag for you and saves it. `once` (whole scene, §4) and `first_time` (part of a scene) are different words on purpose.
- `fire name(args)` raises an event that `on event` rules react to. With `after 3 days` or `at day 10` it is queued for later (`at` needs the game clock's own name). `after 3 days` with a block under it runs the block later.
- `x += 3 lasting 2 days` and `x += 3 until <condition>` are temporary effects; they never change the base value. The word `for` is not used for this, so it cannot be mistaken for a loop.
- `gains` and `loses` do what the thing after them says: `ann gains 10 gold` (`gold += 10`), `ann loses 10% mood`, `bag gains "sword"` (list add), `tags gains "x"` (set add), `seen gains "goblin"` (counter +1), `ann gains Armed` (a trait). `gain 5 gold` is the same with no subject.
- `stop` leaves the nearest loop; `skip` jumps to its next round. Both are errors outside a loop. (`continue` is something else, so there is no clash.)
- `todo "text"` prints a marker, plays on, and is counted by the checker (N001).
- `repeat` and `while` loops are stopped with an error after 100000 rounds, so a mistake never hangs.
- `priority` accepts a negative number (`priority -1` for a fallback scene).
- `force next` is only allowed when `allow_force = true` is set under `[project]` in `ley.toml` (checked after parsing).

## 7. Expressions

From loosest to tightest binding:

```
expr          = coalesce ("if" or_expr "else" expr)?          # a if cond else b
coalesce      = or_expr ("??" or_expr)*                       # a ?? b: b when a is a missing item
or_expr       = and_expr ("or" and_expr)*
and_expr      = not_expr ("and" not_expr)*
not_expr      = "not" not_expr | comparison
comparison    = span (comp_op span)?
span          = sum (".." sum)?                               # 1..5, whole numbers, both ends included
comp_op       = "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not" "in"
sum           = term (("+" | "-") term)*
term          = unary (("*" | "/" | "%") unary)*
unary         = "-" unary | postfix
postfix       = primary ("." NAME | index | args)*
index         = "[" ( expr ("," expr)* | expr? ":" expr? ) "]"
call_expr     = a postfix whose last suffix is args
primary       = INT | DOUBLE | TEXT | "true" | "false" | NAME
              | "(" expr ")" | tuple | list | map_or_set
list          = "[" (expr ("," expr)* ","?)? "]"
              | "[" expr "for" NAME "in" or_expr ("where" expr)? "]"      # list comprehension
tuple         = "(" ")" | "(" expr ("," expr?)+ ")"
map_or_set    = "{" "}"                                          # an empty map
              | "{" expr ":" expr ("," expr ":" expr)* ","? "}"  # a map
              | "{" expr ("," expr)* ","? "}"                    # a set
```

- **Text works like Python text.** `+` joins text (`"a" + name`), `*` repeats it (`"ab" * 3`), `in` and `not in` test for a piece inside text, and `==`, `<` and the others compare it. There is no automatic conversion: `"Gold: " + gold` is an error when `gold` is a number; write `"Gold: {gold}"` instead. Text functions (`upper`, `lower`, `length`, `join`, `split`, ...) are part of the standard library, not the grammar.
- **Collections.** `(1, 2)` is a tuple, `[1, 2]` a list, `{1, 2}` a set, `{"a": 1}` a map, and `{}` an empty map. Lists, tuples and text can be sliced (`xs[1:3]`); a grid takes two indexes (`g[2, 3]`). Methods are called with a dot (`queue.enqueue(x)`). See [STDLIB.md](STDLIB.md).
- **Comparisons do not chain.** `1 < x < 5` is an error; write `1 < x and x < 5`.
- `and`, `or`, `not` are words, not symbols. There is no `&&`, `||` or `!`.
- List items and map keys are ordinary expressions, so words must be quoted: `["sword", "torch"]`, `{"sword": 10}`.
- `=` is assignment (a statement); `==` is comparison (an expression). An assignment cannot appear inside an expression.

## 8. Types

```
type          = "int" range? | "double" range? | "bool" | "text"
              | ("list" | "set" | "stack" | "queue" | "deque" | "pqueue"
                 | "counter" | "grid") "[" type "]"
              | "map" "[" type "," type "]"
              | "(" type ("," type)+ ")"
              | NAME
range         = "[" signed ".." signed "]"
signed        = "-"? (INT | DOUBLE)
```

A `NAME` type refers to an entity, enum or trait. `int[0..100]` is a whole number from 0 to 100, both ends included.

## 9. Text interpolation

Inside `TEXT`, braces insert things:

```
interpolation = "{" interp_body "}"
interp_body   = conditional | variants | expr
conditional   = "if" expr ":" text_part*
                ("|" "else" "if" expr ":" text_part*)*
                ("|" text_part*)?
variants      = (("cycle" | "stick") ":")? text_part* ("|" text_part*)+
```

The parser decides which form it has by looking at the contents:

1. Starts with `if` followed by a space: a **conditional**. The condition ends at the first `:`. Further alternatives follow `|`: any number of `else if cond: text`, then optionally one plain text for "otherwise" (which must be last). Example: `{if hungry: She frowns.|else if tired: She yawns.|She smiles.}`. An alternative that starts exactly with `else if ` is always read as a chain link; to write those words literally, escape the first space or reword.
2. Starts with `cycle:` or `stick:`, or contains a `|` outside nested braces: **variants** (two or more alternatives).
3. Otherwise: an **expression**, whose value is inserted. `{name}` and `{gold + 1}` are expressions.

Alternatives are themselves text and may contain nested `{ }`. A literal brace or bar is written `\{`, `\}`, `\|`. A quoted text inside `{ }` is allowed and may itself contain `{ }`.

## 10. Rule files (provisional)

Custom lint rules (SPEC §10) are written in the rules inbox, `rules.inbox.ley`. They use the same layout rules and expressions as above, with this extra shape:

```
lint_decl     = "lint" CODE TEXT NEWLINE INDENT lint_clause* lint_stmt+ DEDENT
CODE          = letter digit digit digit
lint_clause   = "severity" ("error" | "warning" | "hint") NEWLINE
lint_stmt     = lint_for | lint_if | report | suggest | fix
lint_for      = "for" "each" query ("where" expr)? block
query         = NAME+                      # a phrase from the fixed vocabulary
lint_if       = "if" expr block ("else" block)?
report        = "report" TEXT NEWLINE
suggest       = "suggest" TEXT NEWLINE
fix           = "fix" NAME args NEWLINE
```

The `query` phrases (`scene`, `hub`, `rule`, `entity`, `variable`, `group of bool variables sharing a prefix`, and so on) come from a closed vocabulary that will be defined together with the program-model reference. Inside rule files, `lint`, `severity`, `report`, `suggest`, `fix` and `where` are reserved. In normal `.ley` files they are ordinary names.

## 11. Reserved words

```
scene once always first_time takes finish_game rule entity trait is has requires hub call
return continue when priority fn enum force sequence every on event fire
whenever modifier while
after unless repeat stop skip todo gain gains lose loses lasting until cooldown where by
if else for each in match and or not true false import as relation record
```

Context-dependent words (reserved only where they are used): `chance`, `tag` and `cooldown`-style clause words such as `chance` and `tag` at the start of a scene or rule clause (so `chance(0.5)` and a variable called `tag` both still work, but the scene-header meaning wins at the start of a clause line); `times` after `repeat N`; `takes` as a scene header clause; `next` after `force`; `cycle` and `stick` at the start of `{ }` in text; `int`, `double`, `bool`, `text`, `list`, `set`, `map` in type position; `between` and `symmetric` in relation declarations; time units (`tick`, `day`, ...) after `every` and `takes`.

A reserved word can appear inside quoted text and as part of a longer name (`once_upon`). A name that is exactly a reserved word is an error: *"`once` is a reserved word and cannot be used as a name."*

## 12. Decisions made while writing this, and open items

These are new or tightened rules the grammar needed. All nine were confirmed on 2026-12-19.

**Decided and confirmed**

1. **`fire` and `event`.** The spec had `on event` rules but no way to start an event. Added `fire name(args)` and an optional `event name(params)` declaration (for typing and the graph).
2. **Scenes with parameters.** `scene greet(who: Npc)`, run with `call greet(barkeep)`. The spec's "one scene with a parameter" suggestion needs this.
3. **Assigning to an unknown name is an error.** Variables are created only by a top-level declaration (or by `let`, inside a scene or a `fn`). A typo like `golld = 5` inside a scene is caught, not silently turned into a new variable.
4. **Quoted words in lists and maps.** The spec showed `[sword, torch, rope]`; that would mean three variables. Now `["sword", "torch", "rope"]`. SPEC §7.4 is updated.
5. **Shared namespace.** All files in a project are one namespace; `import` is for libraries. Module and namespace rules for libraries remain open.
6. **Two-space indentation, tabs rejected.**
7. **`takes N unit`** takes a number literal and a unit word, not an expression, in v1.
8. **Comparisons do not chain.**
9. **`match` arms** are `value, value` followed by a block, with an optional `else`.

**Settled on 2026-12-19**

10. Quoted text inside `{ }` is allowed, as in Python.
11. `{if ...}` takes `else if` chains.
12. Text operators follow Python: `+`, `*`, `in`, comparisons. No automatic number-to-text conversion.
13. Part-of-a-scene once-only blocks use `first_time` (with optional `else`), kept separate from the whole-scene `once`. Confirmed.
14. **Relations** between two things (such as trust between two characters) are declared with `relation` and read or set with two indexes: `trust[barkeep, guard] += 5`. A set type, `set[T]`, joins `list` and `map`. Accepted on 2026-12-19.
15. **Collections.** The language has `list`, `tuple`, `set`, `map`, `stack`, `queue`, `deque`, `pqueue`, `counter`, `grid` and `record`, with unpacking and slices. Details in STDLIB.md.

**Still open**

1. The query vocabulary for rule files (§10) is defined in [PROGRAM-MODEL.md](PROGRAM-MODEL.md) §8 and was approved as a starting set, to be extended later.
2. Whether `relation` needs a way to list a thing's relations (for example "everyone barkeep trusts above 60") beyond a `for each` loop.

## 13. Checking the grammar

`tools/check_grammar.py` is a hand-written parser that follows this document. It builds no tree; it says whether a file is valid and reports the first error.

```
python3 tools/check_grammar.py tests/showcase/tideglass/world/setup.ley
python3 tools/check_grammar.py --selftest
```

The self-test holds 33 snippets that must parse (every construct above) and 27 that must be rejected with the right message (tabs, odd indents, reserved names, chained comparisons, unclosed text and braces, and so on). When this grammar changes, the prototype and its tests change with it. The Rust compiler will replace the prototype and keep the same test list.


## Added in the ChoiceScript-gap plan

```
gain_tail    += amount ("toward" ("max" | "min" | sum))? NAME? duration?     # toward needs a percentage
image_stmt   "image" TEXT ("alt" TEXT)? NEWLINE       # prints ![alt](file); the web player draws it
text forms   {bold: T}  {italic: T}  {link: T | ADDRESS}  {option EXPR: T|T|T}  {once: T}
```
