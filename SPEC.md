# Ley: Language Specification (Draft v0.2)

Status: design draft. Decisions are agreed; the formal grammar is not yet written.
File extension: `.ley`. Pronounced "lay" (Spanish *ley*: law, rule; also *ley lines*).
Licence: Apache 2.0.

> **Who this is for.** Ley is for people who write stories and want worlds that behave. You should be able to write a good game without ever calling yourself a programmer.
>
> **How to read this document.**
> - **Story authors:** read §3 to §6, then stop. That is everything you need. A one-page plain-words glossary is in the [README](README.md#plain-words-glossary).
> - **Anything marked *Advanced*** can be ignored until you want it.
> - **§2, §9 to §13** are for people building the tools and for team leads. Authors can skip them.
> - **Developers:** everything, plus the notes in the README.

---

## 1. Goals

1. **Easy to write.** Reads like pseudocode. Friendly errors. Every fix can be undone.
2. **Powerful when needed.** Functions, lists, maps, entities, traits, modules, optional types.
3. **Fast.** Rust core, bytecode virtual machine, WebAssembly runtime for browsers and phones.
4. **Simulation-first, but optional.** Define how the world behaves (rules) and let it run in the background, or hand-write every scene, or mix both.
5. **No spaghetti.** No free `goto`. One definite game loop.
6. **Open.** Apache 2.0. Games made with Ley belong entirely to their authors. No royalties, no licence fees, ever.

## 2. Agreed decisions

| # | Topic | Decision |
|---|-------|----------|
| 1 | Syntax | Indentation-based, pseudocode-like. The formatter fixes indentation. |
| 2 | Typing | Gradual: the compiler infers types; authors may add them. |
| 3 | Project layout | Many files with imports. Single-file mode for beginners. |
| 4 | Text | `{name}` interpolation, `{a|b|c}` variants, `{if x: a|b}` inline. |
| 5 | Rule style | Tick rules (slow change) and event rules (reactions). Both. |
| 6 | Rule conflicts | Explicit priorities; the inspector shows which rule won and why. |
| 7 | Determinism | Same seed gives the same playthrough. Always. |
| 8 | Sim vs scripted | A hand-written scene overrides the sim; the NPC is flagged as scripted. |
| 9 | Implementation | Rust core, compiled to WebAssembly for the web. |
| 10 | Parallelism | The tester runs playthroughs in parallel. The sim stays single-threaded and deterministic at first. |
| 11 | Saves | Snapshots for loading; replay logs for bug reports and testing. |
| 12 | Licence | Apache 2.0. |
| 13 | ChoiceScript import | A one-way importer later, built clean-room from public behaviour. Not in v1. |
| 14 | Name | Ley, file extension `.ley`, repo `ley-lang`. |
| 15 | Scene choice | Highest priority wins. Seeded randomness breaks ties only. Weighted random is opt-in. |
| 16 | Sequence breaking | Allowed for experts, behind an explicit project flag. |
| 17 | Player agency | `hub` scenes give the player control. The compiler asks when a scene ends with no hub or continue. |
| 18 | Inheritance | `is` (single parent, shallow) plus `has` (traits). `is`, `has`, `requires` are reserved words. |
| 19 | Tooling | One tool, `ley`, with `check`, `format`, `fix`, `run`, `test`, `graph`, `build-rules`, `rules`. Command names are full words. |
| 20 | Custom rules | Written in pseudocode in a rules inbox file; `ley build-rules` converts them into `ley.toml`. |
| 21 | Play once | A built-in `once` word marks a scene that can play only one time. |
| 22 | Type names | Proper names: `int` (whole number), `double` (decimal number), `bool` (true or false), `text` (words). |
| 23 | Ending a game | The reserved word `finish_game` ends the game. |
| 24 | Time | The base unit is the `tick`. Each project can name its tick and define bigger units in `ley.toml` (see 6.1). |
| 25 | What the player sees | Story text and a list of choices, like Twine or ChoiceScript (see 8.1). |
| 26 | What makes time pass | Every scene takes 1 tick by default. A scene or a choice can say `takes N ticks` (or `takes 2 days`) to override it (see 6.1). |
| 27 | Formal grammar | Written in [GRAMMAR.md](GRAMMAR.md) and checked by a reference parser. Its §12 lists the choices that need your confirmation. |
| 28 | Grammar rules | Confirmed: `fire` and `event` declarations; scenes with parameters; assigning to an unknown name is an error; quoted words in lists and maps; one shared namespace per project; two-space indentation with tabs rejected; `takes N unit` with a number and a unit; comparisons do not chain; `match` arms as `value, value` plus a block with optional `else`. Details in GRAMMAR.md §12. |
| 29 | Program model | Defined in [PROGRAM-MODEL.md](PROGRAM-MODEL.md): the items, relations and derived facts the compiler tracks; the graph JSON; the closed vocabulary for custom rules. Every derived fact is marked definite or possible. |
| 30 | Text | Python-style text rules: nested quotes allowed inside `{ }`, `{if ...}` takes `else if` chains, `+` joins text and `*` repeats it, `in` tests for a piece of text, no automatic number-to-text conversion. `first_time` marks a part of a scene that runs once. |
| 31 | Relationships | A `relation` declaration holds a value for each pair of things, read as `trust[a, b]`; `symmetric` makes it the same both ways (see 6.3). Accepted. |
| 32 | Stats screen | Optional, after version 1. Authors list `show` values in `ley.toml`, plus an explicit `hide` list that always wins (see 8.1). |
| 33 | Randomness | Separate seeded streams for scene tie-breaks, text variants and author dice (see 8). |
| 34 | Libraries | One shared namespace per project; imported code is used through its alias and tagged `library` (see 7.6). |
| 35 | Events | Event details may be typed; typing is optional (see 6). |
| 36 | Translation and accessibility | Stable ids on text lines for later translation; plain structured player output for screen readers (see 8.1). |
| 37 | Data structures | The full set in version 1: `list`, `tuple`, `set`, `map`, `stack`, `queue`, `deque`, `pqueue`, `counter`, `grid`, `record`. Fixed iteration order, copy-on-assign, saved with the game. Listed in STDLIB.md. |
| 38 | Program model | Shallow "possible" analysis at first; no near-duplicate scene detection in version 1; one sample playthrough per ending in run reports; model exposed as JSON first; the simulation checks and the custom-rule vocabulary are approved as a starting set. See PROGRAM-MODEL.md. |
| 39 | Comments, hints, percentages | `#` starts a comment anywhere on a line (not inside quoted text). A hub option can start with `hint "..."`, extra flavour shown with the option. `25%` is a number; `x -= 10%` changes `x` by a share of its current value, `x -= 10` by a flat amount; `chance(30%)` is a percentage check. See GRAMMAR.md §4 and STDLIB.md §10b. |
| 40 | State-based triggers and modifiers | `whenever` (fires when a condition turns true, checked after every change settles, repeated until calm), scenes started by `whenever` or `on event`, and `modifier ... while` continuous effects that change how a value reads without changing it. Inspired by Magic: The Gathering's state-based actions, triggers and continuous effects. See 6.4. |
| 41 | Reading the time | The game clock is named after the tick: with `tick = "day"` you write `day` (`when day > 20`, `"Day {day}"`). It starts at 1 (`start` in `[time]` changes that). `tick()` stays as an expert alias for the raw count. See STDLIB.md §12. |
| 42 | Delayed things | `fire event after 3 days`, `fire event at day 10` and `after 3 days` (with a block under it) run later. Time units come from `ley.toml`. They are queued and run at that tick, before the day's scenes. See 6.5. |
| 43 | Temporary effects | `x += 3 lasting 2 days` and `x += 3 until <condition>` put a temporary effect on top of a value, like Magic's "until end of turn". They never change the base value. The word `for` is not used, so it cannot be mistaken for a loop. |
| 44 | Cooldown and chance | `cooldown 3 days` and `chance 40%` on scenes and rules; `every day, chance 10%` on a rule. `chance` uses the `world` random stream (rules) or the `director` stream (scenes). |
| 45 | Random curves | `rand`, `bell`, `normal`, `poisson`, `exponential`, `triangle`, `rand_low`, `rand_high` (STDLIB.md §11). All use seeded streams only. |
| 46 | Queries | `for each n in Npc where ...`, `count`, `any`, `all`, `none`, `max`, `min`, `sum`, `average`, `median`, `sorted` over `n in Npc where ... by ...`, plus list comprehensions `[n.name for n in Npc where ...]`. A query is only allowed as an argument or after `for each`, never as a bare assignment value. The checker suggests these when it sees the long way (S001 to S004). |
| 47 | gains and loses | `ann gains 10 gold`, `ann loses 10% mood`, `gain 5 gold`, `bag gains "sword"`, `ann gains Armed`. What it does depends on what follows: a number (and a field name), a percentage, a list or set item, a counter key, or a trait. |
| 48 | Loops and shorthand | `repeat N times`, `while`, ranges `1..5`, `stop` and `skip` (only inside a loop), `unless`, `a if cond else b`, and `a ?? b`. There is **no null value**, so `??` supplies a default only for a *missing item* (absent map key, position past the end of a list, empty query). |
| 49 | Text helpers, pronouns, history, tags, checks | `plural`, `article`, `the`, `join_and`, `join_or`, `words`, `ordinal`; a `pronouns` field gives `{n.they}` `{n.them}` `{n.their}` `{n.are}` `{n.s}` and capitalised forms; every scene, event and rule has `.times`, `.last`, `.since`; `tag "x"` and `scenes("x")`; `check` and `check_chance`; `todo "..."`. |
| 50 | Goal testing | `ley test --goal ending:NAME`, `scene:NAME` or `tag:NAME` searches the player's choices and prints the seed and choices that get there, or says it found none (and whether it tried every path). It is a search, not a proof for every seed. |
| 51 | Parsing rule for `unless` | A line `unless <condition>` at the top of a scene, with no indented block under it, is a scene condition (like `when ... and not ...`). With a block under it, it is an `unless` statement. One rule, decided by the next line. |
| 52 | Sets keep insertion order | A `set` iterates, prints and compares in the order items were added. Nothing in a program may depend on the Python (or any) hash order, so the same seed always prints the same bytes. |
| 53 | One random stream per `chance` site | Every `chance` clause (scene, rule, trigger) has its own stream named from the seed and its place in the file. A `chance` is rolled only for scenes in the priority group being considered. Director ties are broken by scene name, never by file order. Adding a scene never changes the dice of another. |
| 54 | `until` is checked at settle points | A temporary effect ending with `until <condition>` is evaluated when the game settles (after rules, events and scenes), never when it is read, so what a reader sees never depends on when it was looked at. |
| 55 | One rounding rule | Halves round away from zero everywhere (`round`, percentages on ints, text). `sum` adds left to right. Doubles print with up to 6 significant digits and never in exponent form. |
| 56 | Declared number types are enforced | An `int` can never hold 3.5 (an error, not a silent cut), and a `double` always holds a double. `int(x)` of a non-whole double is an error: use `round`, `floor` or `ceil` to say which way. |
| 57 | Percent is a value | `p = 10%` followed by `x -= p` means the same as `x -= 10%`. A `-` or `.` straight after `%` is read as an operand (`7%-3` is 7 modulo -3). |
| 58 | Names never mean two things | See §7.5: duplicate and clashing names, including built-ins and the clock name, are errors. |
| 59 | Missing items are one kind of error | A missing map key, list position, empty `max`/`min`/`average`/`median`/`pick`/`pop`/`dequeue`, `remove` of an absent item, or `get(k)` without a default are all the same "missing" error. `a ?? b` and `default=` answer that error and nothing else. There is no null value. |
| 60 | Renames to avoid clashes | `a()` is now `article()`, `low()`/`high()` are `rand_low()`/`rand_high()`. |
| 61 | `match` arms may be ranges | `1..5` as an arm. |
| 62 | `gains` on collections | `list gains x` appends; `set`/`counter` add; a trait name adds the trait. |
| 63 | `%` is floor modulo | The result has the sign of the right-hand side (`-1 % 5` is 4), as in Python. A future compiler must match it. |
| 64 | Hub options: `needs` and `once` | `"text" if A needs B once`: `if` hides, `needs` shows the option locked, `once` hides it after use. |
| 65 | Who knows what | Every entity has a `knows` set; `who_knows(fact)`, `tell(speaker, listener, fact)`. |
| 66 | NPC goals | `want_X()` and `do_X()` functions, `act(who)`, `best_action(who)`, `scores(who)`; ties go to the lowest name. |
| 67 | Achievements | Declared under `[achievements]` in `ley.toml`; `achieve`, `achieved`, `achievements`. |
| 68 | Author testing tools | `ley words PROJECT` counts the words a player can read; `ley test PROJECT --every-option` tries every choice path and names options that never come up. |
| 69 | Local values with `let` | `let x = 3` inside a scene or `fn` makes a value that lives only there (not saved). `let` is a reserved word. A `let` may not reuse the name of a global, character, scene, function, built-in or the clock, and two different `let`s of one name in one scene are an error; re-running the same `let` (in a loop or hub) just restarts it. Plain `=` on an unknown name stays an error. |
| 70 | a or an | `article(word)` chooses by how the word sounds (hour, university, FBI, 8, 11th, x-ray, unimportant). Lint S005 warns when a text writes "a" or "an" straight before a `{value}`. |
| 71 | `grammar` | `grammar name` with indented rules `rule = "text" \| "text"`. `{name}` in any text writes the `start` rule. Inside a grammar, a `{word}` naming one of its rules is filled in by that rule; other `{...}` work as usual. Picks use the `text` random stream and never repeat the previous pick of the same rule. Rule names may not be used for anything else. Lint S006 suggests a grammar for 3 lines in a scene starting alike, or a text with 3 or more `{a\|b}` choices. |
| 72 | Grammar weights | An alternative may be followed by a percentage: `"" 70% \| " slowly" 30%`. Alternatives without one share the rest equally. Weights must total 100% when all have one, and never exceed it. A weighted rule follows its odds exactly (a repeat is allowed); a rule without weights never repeats its previous pick. `""` is an empty alternative. |
| 73 | Player input | `ask(question[, samples])` reads a typed line and gives text. Answers are saved in the save file next to the choices, so replays are the same; automatic players pick a sample with the `player` stream. `choose_pronouns(who)` is a menu on top of `ask`. A custom pronoun set may end in `/plural` (six parts) to take plural verbs. |
| 74 | Options from data | A hub may contain `for each NAME in SOURCE [where COND]` with option(s) indented below: one option per item, in source order, with the name usable in the option. `once` is per item. `choose(items, question[, labels])` is the menu without a hub. |
| 75 | The player character | `player Kind` (or `Kind player`) declares the one player character, always named `player`. `sheet()` makes its character sheet; `ley run --sheet` and the `stats` command at the play prompt show it. `choose_pronouns()` defaults to it. |
| 76 | One-time choice | `choice` shows the options once and the scene goes on after the pick (a `hub` repeats). Takes the same option words as `hub` (`if`, `unless`, `needs`, `once`, `once greyed`, `for each`), and an optional last `else` option that runs when nothing can be picked. `hub once each` makes every generated option one-shot. | ChoiceScript `*choice`, `*hide_reuse`, `*disable_reuse` |
| 77 | Scene and function defaults | `scene talk(approach, loud = false)`: a parameter with `= value` may be left out in a `call`; parameters with defaults go last. Calls may use names: `call talk(approach="charm")`. | `*gosub_scene` + `*params` (no defaults, positional only) |
| 78 | Option labels | `"text" as name` gives a choice or hub option an id; `picked()` gives it afterwards (or "" when unlabelled); `picked_number()` gives its position. | none (set a variable in each option) |
| 79 | `pause` | `pause` / `pause "Button"` shows one button and waits (a one-option `choice`). | `*page_break` |
| 80 | `restart_game()` | Ends the run with the ending "(restart)"; a person playing starts again from the top and keeps achievements. After `finish_game` a player is offered "Play again?". | `*restart` |
| 81 | Typed numbers and blanks | `ask_number(q, lo, hi)` re-asks until a whole number in range; `ask(q, samples, allow_blank=true)` accepts an empty answer. | `*input_number` |
| 82 | Fairmath | `x gains 20% toward T` / `loses 20% toward T` moves x that share of the way to T (`toward max` / `toward min` use the declared range `int[0..100]`). `[project] percent_mode = "fairmath"` makes every `+= p%` / `-= p%` fairmath (to the range top / bottom; no range is a clear error). `lasting` percentages stay modifiers. | `*set x %+ 20`, `%-` |
| 83 | Text styles and links | `{bold: ...}` `{italic: ...}` `{link: words \| address}` (shown as `**x**`, `_x_`, `[words](address)`). | `[b]`, `[i]`, `*link` |
| 84 | Text by number, once | `{option n: a\|b\|c}` picks the n-th (1 first, the last when too big); `{once: text}` shows once. | `@{n a\|b\|c}` |
| 85 | Logs and enum steps | `log(x)`, `log(x, base)`, `ln(x)`; `next_value(v)` / `previous_value(v)` step through an enum and wrap. | `log(x)` |
| 86 | Project metadata | `[project] title`, `author`, `id` in ley.toml; the title prints as a header line when the game starts. | `*title`, `*author` |
| 87 | Richer achievements | `[achievements.name]` tables with `title`, `description`, `points`, `hidden`; `achievement_points()`; people playing keep them in `.ley-achievements` (not in tests). | `*achievement id visible points "Title"` |
| 89 | Saves, Back and checkpoints | A save is still a replay (seed, choices, typed answers) plus the **text** of each option picked. At a choice the player can type `back` (undo the last choice), `back NAME` (return to a `checkpoint("NAME")`), `save NAME`, `load NAME`, `saves`, `checkpoints`. Slots live in `.ley-saves/NAME.leysave`; a name is letters, digits, `-` and `_` only. `[project] allow_back = false` turns `back` off. | the Save/Restore menu (no author-named points, no Back) |
| 90 | Save migration | If the game changed since a save was made, the save replays by option text: `[renamed]` in ley.toml maps old text to new; a gone option stops the replay there and hands control to the player. A save from before option texts were kept is refused unless `--force-load`. | none (ChoiceScript saves break) |
| 91 | Typed answers are text | `ask`, `ask_number` and `ask_text` answers are never run and never read as a template; control characters, invisible direction marks and anything past `[limits] answer_chars` (default 200) are removed; an answer that is empty after cleaning uses the first sample. | none |
| 92 | Setup tables (`ley build-rules`) | A `setup/` folder turns tables into game data. `setup/Kind.csv` (header `id,field,...`) or `setup/Kind.toml` (`[id]` tables) makes `entity Kind` with one instance per row; field types are read from the cells (int, float, true/false, else text; `field:type` in a CSV header forces one). `setup/rules.csv` (`name,when,do`) makes rules (`when` starts `every` or `whenever`; same-name rows join). `setup/config.toml` gives defaults for ley.toml (ley.toml wins). Built in memory on every load, so it is always current; `ley build-rules PROJECT` writes the same text to `generated/rules.ley` (a preview the loader ignores). Text cells are plain data (braces, bars, quotes, backslashes and control characters are escaped); names must be plain identifiers, not Ley words. | none (ChoiceScript has no tables) |
| 93 | Scene headers | `scene s once` and `scene s always` need no `when true`; `scene s when COND once` fits on one line. The same words work on the line below. `always` or a bare `once` means "eligible now"; a scene with no trigger at all and no caller is still F001. | `*goto_scene` |
| 88 | Stats screen | `fn stats_screen(who)` replaces the plain sheet for `sheet()`, `--sheet` and the `stats` command; `bar(value, most[, width])` draws `[####------]`. Showing it never changes the game. | `*stat_chart` |
| 64 | Safety limits are settings | `loop_rounds` (100000), `hub_rounds` (500), `settle_rounds` (100), `call_depth` (200), `scenes` (2000) and `output_chars` (5,000,000) under `[limits]` in `ley.toml`. Every runaway ends with an error that names the setting to raise, never a hang. |
| 65 | The random generator is fixed | xoshiro256** seeded from FNV-1a 64 and SplitMix64 of the text `<seed>:<stream>`; `random()` is the top 53 bits; `below(n)` is unbiased by rejection; shuffle is Fisher-Yates from the end; `ln`, `exp` and `cos` are written with + - * / only so they are bit-identical everywhere. Fully specified in `proto/ley_proto/rng.py`, ported to `core/src/rng.rs`, and pinned by `tests/rng_vectors.json`. A generator's state is four numbers, so snapshots can store it. |
| 66 | Several ways to write one thing, on purpose | `x gains 5`, `gain 5 x` and `x += 5` all work; the style guide recommends `gains` for story text and `+=` for plain maths. `m.get(k, d)` and `m[k] ?? d` are the same. `repeat 3` and `repeat 3 times` are the same. `count(xs)` counts items matching a condition and `length(xs)` counts items; both accepted for a plain list. `rand`, `random_int` and `roll` stay (ChoiceScript habit, plain, dice notation). Each pair is listed in the style guide; none changes behaviour. |
| 67 | `every N days` and `every_nth(N)` differ on purpose | `every 5 days` fires 5 days after the last time it fired (days 6, 11, ...). `every_nth(5)` is true when the day number is a multiple of 5 (5, 10, ...). The first is a rhythm from the start, the second is a calendar position. Use the one that says what you mean. |
| 68 | Libraries | `import combat as fight` reads `libs/combat.ley` (`import a.b` reads `libs/a/b.ley`). Everything it declares comes in as `fight.name`, in the library and in your code, so a library cannot clash with the game or another library. Libraries may import libraries. A typo like `fight.hpp` is an error naming the library. `libs/` files are never part of the game's own namespace. |
| 69 | `ley format` and `ley fix` | `format` changes layout only (trailing spaces, blank lines, one blank line before each top-level declaration) and refuses to write unless the token stream is unchanged; running it twice gives the same file. `fix` applies the linter suggestions that have one obvious rewrite (S001, S003, S004), only writes a file that still parses, and keeps comments. `--check` lists what would change and exits 1. |
| 70 | Saves are replays | A save is the seed plus the player's choices plus a fingerprint of the source; resuming replays them. Possible at every choice point; a changed game refuses an old save unless forced; snapshots come later as an optimisation only. See §12. |

## 3. The game loop

Every Ley game runs the same loop. This is the heart of the language: it is why you never need `goto`.

```
loop until the game ends:
  1. TICK        Advance time by what the last scene cost (default 1 tick;
                 see 6.1). Run tick rules once per tick. (Skipped on the
                 very first pass.)
  2. EVENTS     Handle events that rules fired. These may queue scenes.
  3. DIRECTOR   Collect every scene whose `when` is true.
                Pick the highest priority. Seeded random breaks ties.
  4. SCENE      Run it. The player makes choices. Choices change state
                and may fire events.
  5. SETTLE     Rules react to the changes. Autosave. Back to step 1.
```

If a `hub` is active, the player chooses where to go, and the director waits until the hub finishes.

You can explain any moment of a game as: "On day 14, the *hunger* rule fired, which made Maren irritable, so the director chose *tavern_complaint* because it had the highest priority."

## 4. Control flow

There is no `goto`. You can only:

| Word | Meaning |
|------|---------|
| `call name` | Run another scene, then come back here. |
| `return` | Finish this scene and go back to whoever called it. |
| `continue` | Finish this scene and let the game loop pick what happens next. |
| `hub` | Show options. Each option runs something and returns to the menu. |
| `sequence` | A helper for a fixed chain of scenes (see 4.2). |
| `finish_game` | End the game. Nothing runs after it (see 4.5). |

### 4.1 Hubs

A hub can be big (a town map) or tiny (a single "Continue" button, or a stat check).

```
hub
  "Ask about the missing merchant"
    call ask_about_merchant
  "Buy a drink" if gold >= 2
    gold -= 2
  "Leave"
    location = street
    return
```

### 4.2 Linear stories

If you want a classic chapter-by-chapter story, use `sequence`. It creates scenes in order and tracks progress for you:

```
sequence prologue
  scene wake_up
    "You wake to the smell of smoke."
  scene find_door
    "The door is warm to the touch."
```

### 4.3 Sequence breaking (Advanced)

Turned off by default. A project turns it on with `allow_force = true` under `[project]` in `ley.toml`. Then:

```
force next secret_ending
```

This queues a scene at top priority for the next director pass. It is not a jump: calls and returns still work, saves still work, and the graph shows it as a dashed line so it stays visible.

### 4.4 Missing agency

If a scene ends with no `hub`, `continue` or `return`, the compiler asks:

> This scene ends here. Do you want the story to carry straight on (`continue`), or give the player a choice (`hub`)?

The author decides. The compiler never guesses silently.

### 4.5 Ending the game

A game ends when a scene uses the reserved word `finish_game`:

```
scene reach_the_coast
  when knows_north_road and location == coast
  once

  "The sea opens out before you, grey and endless."
  finish_game "The Long Road"
```

The optional text is the name of this ending. The playtester (§13) uses it to report which endings were reached and how often. A game can have as many endings as you like.

## 5. Scenes

A scene says **when it can happen**, and what happens.

```
scene tavern_arrival
  when location == tavern and not met_barkeep
  priority 10

  "Rain drips from your coat as you step inside."
  "{barkeep.name} looks up. {if barkeep.hunger > 6: She looks tired and irritable.|She gives a short nod.}"

  hub
    "Ask about the missing merchant"
      call ask_about_merchant
    "Leave"
      location = street
      return
```

Because scenes declare their own conditions, adding content means adding a scene. You never edit every scene that might lead to it.

Three facts to know:

- **A scene with no `when` is only reachable with `call`.** It never plays by itself. Use this for the small scenes a menu option leads to.
- **Priority: the higher number goes first.** If two scenes could play, the one with the higher `priority` wins. Without a `priority`, a scene counts as 0.
- **A scene can play more than once** if its `when` stays true. To make it play only one time, add the word `once`:

```
scene tavern_arrival
  when location == tavern
  priority 10
  once
```

  After it has played, the game never picks it again. (If it is also reachable with `call`, `once` blocks that too.)

Scenes can take values to work with. Write `scene greet(who: Npc)` and run it with `call greet(barkeep)`.

## 6. Simulation

Entities hold state. Rules change it in the background.

```
entity Npc
  name: text
  hunger: int = 0
  trust: int[0..100] = 50

Npc barkeep
  name = "Maren"
  trust = 40

rule hunger_grows
  every day, for each person in Npc
    person.hunger += 1

rule betrayal
  on event faction_attacked(attacker, victim)
    for each ally in victim.allies
      ally.trust -= 20
  priority 3
```

Reading it aloud: "Every day, for each person who is an Npc, add 1 to their hunger." The word after `each` (here `person`) is just a name for whoever the rule is working on at that moment. In a scene you refer to one specific person by name (`barkeep.hunger`); in a rule you usually mean everyone of a kind.

- **Tick rules** (`every tick`, or `every day` once you have named your tick) run as time passes. See 6.1.
- **Event rules** (`on event ...`) react to things that happen. A scene or rule starts an event with `fire`, for example `fire faction_attacked(rebels, crown)`. The names in brackets, `(attacker, victim)`, are details the event carries with it, for the rule to use. *Advanced.* You can optionally declare them with types, `event faction_attacked(attacker: Faction, victim: Faction)`, and the compiler will check every `fire` against it. Leaving them untyped is allowed.
- **Priority** decides which rule wins when two want the same value. As with scenes, the higher number goes first.
- **Scripted NPCs.** While a hand-written scene is running for an NPC, the sim leaves them alone. The inspector shows a "scripted" flag.

### 6.1 Time

Time moves in **ticks**. A tick is whatever you decide: a day, a turn, a cycle. You name it once in `ley.toml`:

```
[time]
tick = "day"                          # one tick is called a day
units = { week = 7, season = 90 }    # optional: 1 week = 7 ticks
```

Then `every day`, `every week` and `every 3 days` all work in rules. If you set nothing, `every tick` is the only form. A space game might write `tick = "cycle"` and `every cycle`. A misspelt unit (`every dya`) gets a "did you mean `day`?" fix.

The word **event** is kept for things that happen (`on event faction_attacked`), not for steps of time.

**What makes time pass.** Every scene takes one tick by default. After a scene finishes, the game advances time by its ticks and runs the tick rules. You can override this:

```
scene check_inventory
  takes 0 ticks            # costs no time (menus, cutscenes)

scene long_journey
  takes 3 ticks            # this whole scene takes 3 ticks

  hub
    "Rest until morning"
      takes 8 ticks        # this choice takes 8 ticks
    "Search the cellar"
      takes 2 days         # named units work too
    "Look around"          # no `takes`: costs nothing extra
      "Nothing new catches your eye."
```

Three details:

- **A scene costs time when the game picks it, not when it is `call`ed.** A menu option that calls a small scene does not add a tick for each call. Time is charged to the scene the game chose, plus any `takes` on choices.
- **Staying in a hub costs nothing** unless a choice says `takes`.
- **Several ticks at once** run the tick rules once per tick, in order, so an 8-tick rest changes the world exactly as 8 single ticks would. This keeps the game deterministic.

### 6.2 Inheritance and traits (*Advanced*)

```
entity Guard is Npc
  alertness: int = 5

trait Hungry
  hunger: int = 0
  every day                    # applies to each thing that has this trait
    hunger += 1

entity Wolf has Hungry, Mortal
entity Barkeep is Npc has Hungry
```

- `is` means "is a kind of". One parent. The linter warns beyond two levels.
- `has` adds a trait. A rule inside a trait applies to everything that has it.
- `requires` lets a trait demand things from its users (see 7.3).
- Two traits defining the same field is a compile error that names both.

### 6.3 Relationships

Many simulations need a value that belongs to a *pair* of things, such as how much one character trusts another. Declare it once:

```
relation trust: int[0..100] = 50 between Npc and Npc
relation friends: bool = false between Npc and Npc symmetric
```

Then read and set it with two names in brackets:

```
trust[barkeep, guard] += 5
if trust[a, b] > 10 and friends[a, b]
  "They nod to each other."
```

`trust[a, b]` and `trust[b, a]` are separate values, because trust need not be mutual. Add `symmetric` when it should be the same both ways (friendship). In a rule, `for each other in Npc` lets you work through everyone a character relates to.

### 6.4 State-based triggers and modifiers (*Advanced*)

Three tools, borrowed from the way *Magic: The Gathering* handles a rules-heavy game. You describe **what is true**, and the game notices when it becomes true.

**1. `whenever`: a trigger that watches the state.** After every change settles, the game checks each `whenever` condition. If it has just turned from false to true, the trigger fires **once**. It fires again only after the condition has gone false and come true again.

```
rule faint
  whenever p.hp <= 0, for each p in Npc      # checked for each Npc separately
    fire fainted(p)

scene starving
  whenever hunger >= 5                        # a scene that interrupts
  priority 9
  once
  "You are starving."
  finish_game "Starved"

scene collapse(who)
  on event fainted                            # a scene started by an event
  "{who} collapses."
  continue
```

- **When is it checked?** At every *settle point*: after each choice in a hub, after each scene, after each tick's rules, and after each event has been handled. Not in the middle of a line. Like Magic's state-based actions, the game then **repeats until nothing new fires** (at most 100 rounds, then an error that names the loop).
- **Rules** run their body straight away, highest `priority` first. **Scenes** are queued, and play as soon as the current scene ends, best priority first, **before time moves on**. A triggered scene costs 0 ticks unless it says `takes`.
- A scene is either picked by `when` (the game looks for it) or started by `whenever` / `on event` (it comes to you). Not both.
- When the game starts, conditions that are already true are **not** counted as just-turned-true. Use `when` for "available while true".
- `when` is a state that **allows** a scene; `whenever` is a **change** that starts one.

**2. `on event` scenes.** Described above: `scene name(args)` plus `on event something` starts when `something` is fired, with the event's details as the scene's parameters.

**3. `modifier`: a continuous effect.** A modifier changes what a value *reads as* while a condition holds. The stored (base) value is never touched, so when the condition ends, the value is back to normal on its own. No cleanup code.

```
modifier frostbite
  priority 1                                  # higher priority is applied first
  while cold, for each p in Npc
    p.speed -= 50%                            # 50% less than it would be
  while hunger > 2
    ann.hp -= 1                               # flat
```

- Allowed changes: `+=`, `-=`, `*=`, `/=` and `=` on a variable or a field, with a flat amount or a percentage (`-= 50%`).
- **Everything that reads the value sees the modified one**: text, `if`, rules, `whenever`. **Assigning changes the base**: `p.speed -= 2` works from the base, not the modified value.
- Modifiers are applied in `priority` order, highest first, then declaration order. Put `=` ones first (they replace the base); then `+=` / `-=`; then `*=` / percentages, so the results are predictable.
- Conditions inside a modifier see **base** values, so two modifiers cannot trigger each other in a loop.

### 6.5 Delayed things, temporary effects, cooldowns, chance

```
fire plague after 3 days         # an event, three days from now
fire storm at day 10             # an event on day 10 exactly (the clock's own name)
after 2 days                     # a block of steps, run later
  food += 5
speed -= 2 lasting 3 days        # a temporary effect that drops off by itself
luck += 10% until night          # ... or when a condition turns true

scene market
  cooldown 3 days                # cannot play again for 3 days
  chance 40%                     # eligible on about 40% of days

rule gossip
  every day, chance 10%
```

- Delayed events and blocks wait in one list ordered by (day due, order created). They run at the start of that tick, after the rules, before the scenes.
- `lasting` and `until` effects are applied in the order they were made, after any `modifier` rules. Like modifiers, they change what a value reads as and never the base.
- `cooldown` counts from the last time the scene or rule ran (`x.last`). `chance` is checked only when everything else already makes the scene eligible.
- Every one of these is deterministic for a given seed.

## 7. The language underneath (*Advanced: story authors can stop reading here*)

Everything in this section is optional. A complete game can be written with scenes, hubs, entities and rules alone.

### 7.1 Variables and types

Variables are declared once, at the top level of a file. Setting a name that doesn't exist from inside a scene is an error, so a typo like `golld = 5` is caught and never silently becomes a new variable.

Types let the compiler catch mistakes for you, and you can add them whenever you like, or never. Without them it works out what it can. All of these are valid:

```
gold = 10                       # inferred as a whole number (int)
location: Place = tavern        # annotated
trust: int[0..100] = 50         # a whole number limited to a range
price: double = 2.5             # a number with a decimal part
met_king: bool = false          # true or false
name: text = "Maren"           # words
enum Place = tavern | street | market
```

Strictness is set per project: `relaxed` (type problems are hints), `standard` (clear contradictions are errors), `strict` (everything must be annotated).

The four basic types are `int` (whole numbers), `double` (numbers with a decimal part), `bool` (true or false) and `text` (words). Ranges work on both number types, for example `double[0.0..1.0]`.

### 7.2 Functions

```
fn adjust_trust(who: Npc, amount: int) -> int
  who.trust = clamp(who.trust + amount, 0, 100)
  return who.trust
```

### 7.3 Abstraction

```
trait Merchant
  requires gold: int
  requires fn price_of(item) -> int
```

An entity that `has Merchant` must supply those. If it doesn't, the compiler says exactly what is missing.

### 7.4 Data structures

```
items = ["sword", "torch", "rope"]
prices = {"sword": 10, "torch": 2}
```

The full set is built in, with no import:

| Type | Use it for |
|---|---|
| `list` | items in order (`["sword", "torch"]`) |
| `tuple` | a small fixed group, such as a position `(3, 4)` |
| `set` | unique things: places visited, flags (`"cellar" in visited`) |
| `map` (hash map) | looking things up by name: prices, reputation per faction |
| `stack` | last in, first out: undo history, nested conversations |
| `queue` | first in, first out: tasks, events waiting to happen |
| `deque` | add or remove at both ends |
| `pqueue` | priority queue: most urgent first |
| `counter` | how many of each: an inventory of stackable items |
| `grid` | a board of cells: maps, tile games, puzzles |
| `record` | a plain named bundle of fields, such as a point or an item |

All of them loop in a fixed order, copy rather than share when assigned, and save with the game. Every operation is listed in [STDLIB.md](STDLIB.md).

### 7.5 Reserved words

`scene`, `once`, `first_time`, `takes`, `finish_game`, `rule`, `entity`, `trait`, `is`, `has`, `requires`, `hub`, `call`, `return`, `continue`, `when`, `priority`, `fn`, `enum`, `force`, `sequence`, `every`, `on`, `event`, `fire`, `whenever`, `modifier`, `while`, `relation`, `record`, `if`, `else`, `for`, `each`, `in`, `match`, `import`, `as`, `and`, `or`, `not`, and, in rule files, `lint`, `severity`, `report`, `suggest`, `fix`.

`after`, `unless`, `repeat`, `stop`, `skip`, `todo`, `gain`, `gains`, `lose`, `loses`, `lasting`, `until`, `cooldown`, `where`, `by` (all added with the delayed, temporary, loop and query features).

`chance`, `tag` and `times` are context words, not reserved: they only have their special meaning at the start of a scene or rule clause line (`chance 30%`, `tag "a"`) or after `repeat N` (`times`).

Reserved words can appear inside quoted text and as parts of longer names. Using one as a variable name gives a clear error.

**Names must be unique.** A scene, event, rule, kind, trait, record, enum (and its values), function, variable, instance or relation may not share a name with another of those, with a built-in function, or with the clock's name. A loop or query variable may not reuse a name that already exists. Both are errors that name the clash, so a name never means two things.

### 7.6 Projects and libraries

All `.ley` files in a project folder share one namespace. Code from outside the project is brought in with `import` and used with its alias, such as `import combat as fight`, then `fight.attack(guard)`. The model tags imported code as `library`, and lint rules skip it by default.

## 8. Writing text

```
"Hello, {name}."                              # insert a value
"The door is {open|closed|ajar}."             # pick by a rule (see below)
"{if hungry: She frowns.|She smiles.}"        # inline condition
```

For `{a|b|c}` the default is to pick by seeded random. Variants can be set to `cycle` (in order) or `stick` (random once, then fixed).

**Randomness is kept in separate streams**, all driven by the project seed: one for scene tie-breaks, one for text variants, and one for dice you roll yourself. Adding a text variant therefore never changes which scene the director picks, and a game stays reproducible while you edit it.

### 8.1 What the player sees

The player sees story text and a list of choices, in the style of Twine and ChoiceScript. Choosing one continues the story. Ley itself only decides *what* is shown (text, choices, optional stat values); a separate "player" program decides how it looks. The first player will be a simple web page, and later ones (mobile, custom themes) can be added without changing any game.

**Stats screen (after version 1).** The player can show an optional stats screen, as ChoiceScript's does. Authors choose what appears in `ley.toml`:

```
[stats]
show = ["gold", "barkeep.trust", "Npc.hunger"]
hide = ["Npc.secret_loyalty"]
```

`show` is the list of values the player may see; nothing is shown unless it is listed. `hide` is an explicit **hidden stats list**: values that must never appear in the player's stats screen, even if a broader entry such as `"Npc.*"` would include them. Hidden values stay visible to authors in the inspector and the tester. The linter warns if a value is in both lists.

**Translation.** Text stays inline in the story files. The compiler gives every line of text a stable id, so translations can be attached later in separate files with no change to the language.

**Accessibility.** The player outputs plain, structured text (story text, then the choices as a list), so screen readers work. The web player aims to meet WCAG, and the editor follows platform accessibility rules.

## 9. Tooling (*for tool builders and team leads*)

One command-line tool: `ley`. Authors will mostly meet this through the editor, which runs the same checks live.

| Command | What it does |
|---------|--------------|
| `ley check` | Linter and type checker together. |
| `ley format` | Formats files (indentation, spacing). |
| `ley fix` | Applies safe automatic fixes. |
| `ley run` | Plays a game in the terminal. |
| `ley test` | Runs many seeded playthroughs in parallel and reports problems. |
| `ley graph` | Writes the scene graph as JSON (and optionally Mermaid). |
| `ley build-rules` | Converts the rules inbox into `ley.toml` (see 10). |
| `ley rules export` | Writes built-in rules out as pseudocode to learn from. |
| `ley rules edit CODE` | Moves a rule back into the inbox for editing. |

All commands use full words. There are no cryptic abbreviations.

### 9.1 Rule codes

| Code | Family | Examples |
|------|--------|----------|
| `E` | Errors | undefined variable, reserved word used as a name |
| `T` | Types | wrong argument, value outside `int[0..100]`, missing `requires` |
| `F` | Flow | unreachable scene, dead end, scene ends without hub or continue |
| `S` | Sim | two rules fight over one stat, trait conflict, rule that never fires |
| `N` | Structure | variables that look like a list or map |
| `Y` | Style | inconsistent indentation, overlong scene |

Output:

```
tavern.ley:16:12  T012  `barkeep.trus` is not a field of Npc
                        did you mean `trust`?   [fixable]
```

### 9.2 Fix levels

- **Safe:** typo fixes, formatting. Applied automatically by `ley fix`.
- **Unsafe:** structural changes (for example turning flags into a list). These need your confirmation, show a diff first, and write a **save migration** so old saves still load.

### 9.3 Errors and "did you mean"

- Errors are written in plain language and point at the exact spot.
- Where there are likely fixes, the compiler offers a short ranked list with an **Apply** button.
- Every applied fix is **one undo step**, with a live preview of the effect.
- Ambiguous lines: the compiler proposes its best reading and asks you to confirm. It never guesses silently.

### 9.4 Implicit structure suggestions

The compiler notices patterns and suggests better structures:

| You write | It suggests |
|-----------|-------------|
| `has_sword`, `has_torch`, `has_rope` | A list `inventory` |
| `rep_guild`, `rep_thieves`, `rep_crown` | A map `reputation[faction]` |
| `guard1_hp`, `guard2_hp`, `guard3_hp` | A list of entities with an `hp` field |
| A long chain of `if / else if` on one variable | A lookup table or `match` |
| Three near-identical scenes | One scene with a parameter |

Suggestions only appear above a threshold (default: three matches). "Not now" and "never suggest this here" are always available. Strength is set per project: off, hints, or active.

## 10. Custom rules and the rules inbox (*Advanced*)

Teams can define their own checks in pseudocode (plain-English-style instructions that are not tied to a programming language).

Write them in `rules.inbox.ley`:

```
lint Y010 "Scene is too long"
  severity warning
  for each scene
    if scene.line_count > 80
      report "{scene.name} has {scene.line_count} lines"
      suggest "Split it into smaller scenes"
```

Then run `ley build-rules`:

- Each rule that compiles is added to `ley.toml` **with its pseudocode text kept alongside**, so it can be edited later.
- Rules that fail stay in the inbox with an error comment.
- The inbox is emptied only when everything converts.
- The original inbox is backed up to `.ley/history/` first.
- `--dry-run` shows what would change. `--keep` leaves the inbox untouched.

The words a rule can use to ask about the game (scenes, variables, rules, groups of similar variables, and so on) are listed in [PROGRAM-MODEL.md](PROGRAM-MODEL.md) §8.

Custom rules are **pure queries**: they can read the program, but cannot run scenes, touch files or use the network. They are deterministic and time-limited. Fixes are declarative edits that are previewed as a diff.

## 11. The scene graph

The compiler writes a graph of the whole game. The IDE draws it; the CLI can print it.

**Edges:**
- **Call:** solid. `call`, hub options, `return`.
- **Unlock:** dotted. Scene A sets `met_barkeep`; scene B has `when met_barkeep`. The compiler finds these by tracking which scenes and rules read and write each variable.
- **Force:** dashed. `force next`.

**Views:** Story (scenes, hubs), Sim (entities, rules, events), Variable (everything that touches `reputation`).

**Overlays:** unreachable scenes greyed; dead ends in red; scenes coloured by how often the tester reaches them; a time scrubber that replays a real playthrough and explains each director choice.

**Output format:** plain JSON (`nodes`, `edges`, `warnings`), independent of any editor, so anyone can build another viewer. The exact shape, and the facts the compiler tracks, are in [PROGRAM-MODEL.md](PROGRAM-MODEL.md).

## 12. Saves

A game can be saved **at any moment the player can act** (every choice, which is every moment a save could mean anything), resumed exactly, and replayed anywhere.

- **The save file is the seed plus the player's choices** (`.leysave`, JSON), plus a fingerprint of the game's source. Because the language is deterministic (decision rows 52 to 65), replaying the same choices from the same seed rebuilds the exact same state, including every random roll, every pending `after`, every cooldown and every history count. Nothing else needs saving, so a save can never miss a variable, and one mechanism covers saving, resuming, bug reports ("here is a save that crashes") and the tester's replays.
- **Resuming** replays the choices silently, then shows the last scene and carries on. Prototype: `ley run PROJECT --play` and type `save FILE` at any prompt; `ley run PROJECT --load FILE` resumes; `--save FILE` on any run (even a random or scripted one) writes the save when it ends, including when it stops on an error.
- **A changed game refuses the save** unless told otherwise (`--force-load`), because replaying old choices through new rules can go somewhere else. **Migrations:** a fix that changes the game writes a migration (for example "choice 14 used to be option 3, now option 4") so old saves keep working.
- **Fast loading (later):** replaying a 2,000-choice game takes a moment. The Rust core will also write **snapshots**: the complete state at a choice point (variables, instances, random-generator states, the due-list, history) so a load does not replay. A snapshot is only an optimisation: it carries the choices too, so it can always be rebuilt. This is one reason the random generator must be a small fixed algorithm whose state can be written down (row 65).
- **Cloud and browser saves** are the same file; the WASM build keeps it in local storage or hands it to the host game.

## 13. Testing

`ley test PROJECT --goal ending:NAME` (or `scene:NAME`, `tag:NAME`) searches the player's choices for a way to reach the goal. It prints the seed and choices to replay, or says it found none, and whether it tried every path or stopped at its limit.

`ley test PROJECT --every-option` walks every choice path (for a few seeds) and reports hub options that were never available, and any playthrough that hit an error with the choices to replay it. `ley words PROJECT` counts the words a player can read, per scene.

`ley test` plays thousands of seeded playthroughs across all CPU cores and reports:
- scenes never reached, or always reached
- dead ends and impossible states
- stats that leave their range
- rules that never fire

Failures use the same codes as the linter (for example `F011: reached by 0 of 10,000 playthroughs`).

## 14. Documentation plan

- **A staged tutorial:** one tiny world built in steps. Stats, then one rule, then two rules interacting, then a scene triggered by the sim.
- **Many small example games**, each showing one idea: village economy, plague, escalating rivalry.
- **The rules guide:** the day-and-event simulation explained step by step, with the inspector.
- **Write-without-code guide:** a version of the docs that never uses programming words.

## 15. Open questions

All the questions from earlier drafts are settled. The decisions made in the last round, which you may want to look over, are:

- **Relations** keep the `relation` syntax in 6.3. A rule asks about someone's relations through the built-in `related(relation, thing)`, which returns a map of everyone related to that thing and their value, and a `for each` loop over it. No special query syntax.
- **The `[stats]` format** stays as shown in 8.1. Patterns with `*` (such as `"Npc.*"`) are enough for version 1.
- **Data structures:** the full set above. Open details are in [STDLIB.md](STDLIB.md) §14.

Detail-level open items are tracked in [GRAMMAR.md](GRAMMAR.md) §12, [PROGRAM-MODEL.md](PROGRAM-MODEL.md) §11 and [STDLIB.md](STDLIB.md) §14.
