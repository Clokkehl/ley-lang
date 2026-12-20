# Plan: closing the ChoiceScript gap

Source of truth for what is missing: [CHOICESCRIPT-GAPS.md](CHOICESCRIPT-GAPS.md) (gap numbers below refer to it).
Every step follows the core rule in AGENTS.md: Python reference and Rust core change together and are proven equal in
`tools/run_tests.py`; the feature gets `simple-1/2/3` + `complex` reference examples with a docstring block and a
ChoiceScript block (1:1 where possible, otherwise the reason); and each finished phase is used in `tests/showcase/tideglass`.

## Phase A: story flow (the biggest hole)

| Step | Gap | What | Done when |
|---|---|---|---|
| A1 | 1 | `choice` block (with a keyword-combination test matrix, below): one pick, then the story continues after it. Same option words as `hub` (`if unless needs once hint takes for each`). A choice whose options only print is a fake choice. | A scene can fork and rejoin without splitting; `ley test --every-option` covers each branch; example `67-choice`. |
| A2 | 11b | `else` fallback option for `hub` and `choice` (shown only when nothing else can be picked; body must leave the menu). Removes the "player is stuck" error for the normal case. | Lint says "else must leave"; example. |
| A3 | 12 | `once greyed` (used option stays listed, locked) and `hub once each`. | Example; Python/Rust equal. |
| A4 | 6 | `pause` and `pause "Button text"`. Costs no time or dice. | Tester presses it; saves record nothing extra; example. |
| A5 | 2 | `restart_game` (and the rule that every player offers "Play again" after `finish_game`). Keeps achievements. | Works in `run`, `test`, saves; example. |
| A6 | 7 | `ask_number(q, lo, hi)` and `ask(q, allow_blank=true)`. Answers saved with the choices like `ask`. | Re-asks until valid in live mode; samples in range; example. |

**A1 test matrix.** Before A1 is called done, a generated test runs a `choice` with every combination of option words (`if`, `unless`, `needs`, `once`, `hint`, `takes`, `for each ... where`) and every way an option can end (falls through, `return`, `continue`, `finish_game`, `call`, `force next`), inside a scene, a `sequence`, a function-called scene and a `whenever` scene, and checks Python and Rust agree and that the text after the choice runs exactly when it should. Rules to settle and write in SPEC: all options hidden is an error unless there is an `else`; `once` remembers across replays of the scene; `needs` shows the locked line without letting it be picked; `takes` charges time only for the picked option; `hint` shows only on offered options; `for each` entries are ordered, and nested `choice` inside an option is allowed to any depth.

## Phase B: text and numbers

| Step | Gap | What |
|---|---|---|
| B1 | 5 | `{bold: ...}` and `{italic: ...}` in text; plain output prints no marks. |
| B2 | 4 | **Fairmath, per use and as a project default.** `x gains 20% toward 100` / `toward max` / `loses 20% toward 0` for one line. `[project] percent_mode = "plain"` (today: a share of the current value) or `"fairmath"`: then EVERY percentage `+=`, `-=`, `gains`, `loses` on a number uses fairmath, with no `toward` needed. Raising moves a share of the way to the top of the declared range, lowering a share of the way to the bottom (`int[0..100]`; `x += 20%` is `x + (hi - x) * 20%`, `x -= 20%` is `x - (x - lo) * 20%`). A value with no declared range is an error in fairmath mode ("give it a range, or say `toward N`"), so a gold counter is never silently treated as 0..100. `25% of base`, `chance(30%)` and `*=` are not affected. Both implementations read the mode from `ley.toml`; `ley importer` maps `%+` / `%-`. One rounding rule. |
| B3 | 14 | `{option n: a|b|c}`, `{in order: a|b|c}`, `{once: ...}`. |
| B4 | 17 | `log`, `ln`, enum `next`/`previous`. |
| B5 | 15, 13 | `{link "text": "https://..."}` and `show image "file" alt "..."` (alt required). |

## Phase C: the stats screen and project metadata

| Step | Gap | What |
|---|---|---|
| C1 | 11 | `title`, `author`, `id` in `[project]`; `ley init` makes the id. |
| C2 | 3 | `stats` block with `heading`, `show`, `bar`, `pair`, conditions, and `show each item, n in pack`. Builds on the player `sheet()`: with no `stats` block the default is the sheet. `stats` at the play prompt shows it. |
| C3 | 10 | Achievements with `title`, `points`, `hidden`, `before`, `after`; unlocks persist beside saves; the tester still treats every run as fresh. |

## Phase D: saves that survive a game update

| Step | Gap | What |
|---|---|---|
| D1 | 8 | Snapshot saves keyed by name (variables, instances, streams, due list). New variables get their start value, removed ones are dropped with a warning, `renamed from old` in source for renames. Replay saves stay for bug reports. |
| D2 | 9b | Player spec: Back (undo), Restart, named slots, `.leysave` export; `[project] allow_back = false`. |
| D3 | 9 | Checkpoints: `checkpoint "name"`, `rewind "name" keeping x` (only if an author needs a retry loop). |

## Phase E: the player and distribution

0. **Variables table and project-wide rename (VS Code).** New tool commands first, so any editor can use them: `ley symbols PROJECT --json` (every global variable, plus entity fields, enum values, scenes, functions, instances: name, kind, type, declared range, start value, file and line, how many scenes read it and write it, and flags such as "never read" and "only used in one scene") and `ley rename PROJECT OLD NEW [--dry-run] [--json]` (AST-aware: it changes declarations, uses, `{interpolations}` inside text, `call`/`force next`/`when` references, `needs`, grammar rule names, and `ley.toml` entries such as achievements; it refuses a new name that clashes or is reserved, and reports every edit). A field rename is scoped to its kind (`Hero.gold` does not touch `Shop.gold`). Then the extension: a **Variables** panel (a sortable, filterable table of all globals with click-to-jump, usage counts and warnings) and F2 rename through VS Code's rename provider using `ley rename --dry-run --json`, so it shows a preview of every file touched and undo works. Needs the Rust core as the editor backend (item 3 below), so do 3 first or run the Python tool until then.
1. WASM build of the Rust core; a browser player that offers Stats, Back, Restart, saves, Play again.
2. `ley build web`: one `.html` file (gap 16).
3. VS Code extension talks to the Rust core (colours, errors, branch map) and is tried in a real VS Code.
4. Non-programmer author trial: give the finished docs and one reference folder to a fresh agent and fix what confuses it.

## Not doing (reasons are in CHOICESCRIPT-GAPS.md section 3, SKIP)

`goto`/`label`, `*script`, `timestamp`, store and ad commands, `*delete`, live text, themes.

## Language problems found by the example rebuild

| Problem | State |
|---|---|
| `xs.sort(by=...)` ignored `by` | Fixed (field name as text, `reverse=true`), Python and Rust |
| Rust could not read arrays in `ley.toml` | Fixed |
| `call port.booth`, `fire`, `force next` with a library name | Fixed |
| F001 ignored `force next` | Fixed |
| `type_of` showed Python names | Fixed: `int double text bool list map set tuple percent nothing`, kind name for characters |
| `{if cond: text}` kept the space after the colon | Fixed (one space dropped) in both parsers |
| Scene `call` recursion crashed Rust (stack overflow) and gave a vague line-0 error in Python | Fixed: a scene calling itself too deeply stops at `call_depth` with a clear message |
| GRAMMAR said a first assignment inside a `fn` creates a variable | Doc fixed: use `let` |
| Ordinary words (`count`, `roll`, `floor`, ...) are built-in names | Message now suggests `my_count` / `count_total`; the rule stays (one name, one meaning) |
| `--transcript` only in Rust | Python accepts it |
| Stray `}`, unclosed `{`, unknown escape accepted by the lenient parsers | Fixed in Python and Rust |
| Removing a missing key from a map crashed Python | Fixed (friendly error) |
| Out-of-range stat values only warn (T010) | Open design choice: warn, clamp, or error. Decide before Phase C |

## Order and size

A1 to A6 first (about one working session each for A1, the rest are small). Then B, then C1 and C2 (the stats screen needs
the player sheet that already exists), then D1 (the largest piece), then E. After each phase: full `tools/run_tests.py`,
`tools/run_reference.py`, push, check CI.


## Status (2026-12-20)

Done, in Python and Rust together, with examples 67-81 and showcase use:
- Phase A: `choice`, `else`, `once greyed`, `hub once each`, scene/function defaults and named arguments, option labels (`as`, `picked()`, `picked_number()`), `pause`, `restart_game()`, `ask_number`, `ask(..., allow_blank=true)`.
- Phase B: fairmath (`gains N% toward T`, `percent_mode = "fairmath"`), `{bold:}` `{italic:}` `{link:}` `{option n:}` `{once:}`, `image`, `log`/`ln`, `next_value`/`previous_value`.
- Phase C: `title`/`author`/`id`, `[achievements.name]` tables with points, `achievement_points()`, achievements kept for people playing, `fn stats_screen(who)` and `bar()`.
- Phase D: saves carry option texts, so they migrate (`[renamed]`, gone options hand control to the player); `back`, `back NAME`, `save NAME`, `load NAME`, `saves`, `checkpoints` at a choice; `checkpoint("name")`; `allow_back`; typed answers cleaned (`answer_chars`). Examples 82-85. Rewinding inside a story (`rewind ... keeping`) is not possible with replay saves and is not planned.
- Phase E (part): `ley lint` + editor squiggles for undefined names; `ley build-rules` (setup tables -> entities, rules and config; examples 86), then: `ley symbols PROJECT [--json]`, `ley rename PROJECT OLD NEW [--dry-run] [--json]`, a Variables tab and F2 rename in the VS Code extension.

Not done yet: WASM build (this sandbox has no wasm32 target or network, so it cannot be built here), `ley build web`, the extension running on the Rust core, `ley build-rules`, the non-programmer author trial (Phase E).
