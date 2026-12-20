# Notes for agents working on Ley

Read this first. It is the project's memory: who it is for, the rules the owner has set, how the repo is laid out, and how to check your work.

## What Ley is

An open-source language for interactive fiction and simulation games: an alternative to ChoiceScript and Twine. Extension `.ley`. The name comes from the owner's company, Leylines. Licence: Apache 2.0. Repo: `Clokkehl/ley-lang`.

The owner is **not a programmer by trade**: they write stories and run a trading-card business. Explain things in plain words, short sentences, no jargon. Do not call a thing by a programmer's word when a normal word exists (that is why the clock is named `day`, not `tick()`).

## The owner's design rules (do not break these)

1. **Deterministic first.** The same project, seed and choices must always give the same game. Randomness comes only from the named seeded streams (`director`, `text`, `dice`, `player`, `world`). No wall-clock time, no unordered iteration, no hash order. Sets print and iterate in a fixed order.
2. **No ambiguity.** One meaning per spelling. If a word could mean two things, decide by one stated rule (example: `unless` with no indented block under it is a scene condition; with a block it is a statement) or rename it. Reserved words are reserved everywhere; do not make keywords "contextual" to avoid a clash, rename the example instead.
3. **No duplicates.** Do not add a second way to do something the language already does (`visits(x)` was refused because `x.times` exists). Shorthand is welcome only when it is the *same* idea with less typing, and the checker suggests it (S001 to S004).
4. **One definite game loop, no `goto`.** Highest-priority eligible scene wins; ties are broken by the seeded `director` stream. Sequence breaking for experts, hub scenes for player agency.
5. **Rules/simulation first**, but hand-written sequences work too.
6. **No null.** Nothing silently returns "nothing". A missing item is an error with a clear message; `a ?? b` and `default=` answer it.
7. **Friendly errors** with "did you mean". Full-word commands (`ley format`, never `ley fmt`). `is` is a protected word.
8. **Time is ticks** with an author-chosen name (`day`). A scene costs 1 tick by default; a called scene (`call`) costs 0; `takes N unit` always applies; zero is a legal cost and a legal value.
9. **Magic: The Gathering ideas** are welcome: state-based triggers (`whenever`), continuous effects (`modifier`), temporary effects (`lasting`, `until`).
10. Words the owner rejected: calendar names (season, weekday), `toggle`, `swap`. Use `lasting` not `for` for durations (it looks like a loop).
11. Python-like: `for each x in xs where ...`, `max(xs)`, list comprehensions, `a if c else b`.

## Repo layout

| Path | What |
|---|---|
| `SPEC.md` | The language spec. A decisions table (numbered rows) plus sections. Add a row for every decision. |
| `GRAMMAR.md` | The formal grammar and reserved words. |
| `STDLIB.md` | Built-in functions and methods. |
| `PROGRAM-MODEL.md` | The scene-graph / analysis model. |
| `PROTOTYPE-NOTES.md` | What the Python prototype does, gaps, findings. |
| `tools/check_grammar.py` | Independent grammar checker AND the shared lexer. `--selftest` has GOOD and BAD snippets. |
| `tools/run_reference.py` | Plays every `examples/reference/*/*` project twice; checks it finishes, the output is identical, and the grammar checker agrees. |
| `tools/mkref.py` | Helper used to author reference examples. |
| `proto/ley.py` | CLI: `run`, `test` (also `--goal`), `graph`. |
| `proto/ley_proto/` | `parser.py`, `ast.py`, `interp.py`, `analysis.py`. |
| `examples/reference/NN-feature/{simple-1,simple-2,simple-3,complex}/` | Three simple and one complex example for every feature. |
| `tests/showcase/tideglass` | The large multi-file showcase game (every element of the language). |
| `CHOICESCRIPT-GAPS.md` | Audit of ChoiceScript/Twine/Ink features Ley lacks, with a prioritized list. |

There are two parsers on purpose (`tools/check_grammar.py` and `proto/ley_proto/parser.py`). Every syntax change goes into **both**, written separately, so each checks the other.

## The checklist for adding a language feature

1. Add the syntax to `tools/check_grammar.py` (validator), `core/src/parser.rs` (its Rust port, kept identical) and `proto/ley_proto/parser.py` + `ast.py` (real parser).
2. Add the behaviour to `proto/ley_proto/interp.py`; update `analysis.py` (`walk`, `exprs_in`, `stmt_exprs`, `write_keys`) so the graph and the lints see it.
3. Add GOOD and BAD cases to `selftest()` in `tools/check_grammar.py`.
4. Add **three simple examples and one complex one** under `examples/reference/NN-name/{simple-1,simple-2,simple-3,complex}`. Each starts with an ELEMENT / SHOWS / WHY comment block and ends with `# THE SAME THING IN ChoiceScript: 1:1` or `NOT 1:1`, the latter with the reason ChoiceScript cannot do it and the closest workaround. Add the row to `examples/reference/README.md`.
5. Add a row to the `SPEC.md` decisions table, and update `GRAMMAR.md` and `STDLIB.md`.
6. Run the checks below. Check outputs against hand calculations, not just "it ran".

## How to check your work

```
python3 -I tools/check_grammar.py --selftest      # all pass
python3 -I tools/run_reference.py                 # every example: finished, identical replay, 0 grammar complaints
python3 -I tools/run_tests.py                     # golden, Turing, determinism, errors, fuzz, differential, limits, bench (CI runs this)
python3 -I tools/run_tests.py --update golden     # only after a deliberate output change; review the diff
python3 proto/ley.py test examples/hollowmere --runs 100
python3 proto/ley.py run PROJECT --play         # type `save FILE` at any prompt; resume with --load FILE (saves = seed + choices)
python3 proto/ley.py graph PROJECT                # lints: F (flow), S (suggestions), T (tags/types), N (todo)
python3 proto/ley.py test PROJECT --goal ending:NAME   # search the player's choices
python3 proto/ley.py test PROJECT --every-option       # every choice path: options that never come up, errors with replay
python3 proto/ley.py words PROJECT                     # words a player can read, per scene
```

## Things to know about the prototype

- Working variables must be declared at the top of a file; there are no scene-local variables. Assigning to an unknown name is an error.
- A query (`n in Npc where ...`) is only valid as a function argument or after `for each`. Keep results with a comprehension: `xs = [n.name for n in Npc where ...]`.
- A multi-name assignment needs brackets on the right: `a, b = (3, 4)`.
- There is no automatic number-to-text conversion; use `{x}` in text or `text(x)`.
- Entities are declared `entity Name`, instances `Name inst` with indented values. Rules: `rule name` then `every day` then an indented body.
- A hub repeats until an option ends the scene (`return`), `continue`s, or finishes the game.
- Python prototype is the reference; the Rust core (`core/`, see `core/README.md`) now ports the whole thing: lexer, checking parser, AST parser, imports, runtime and the full CLI (`run`, `test`, `graph`, `format`, `fix`, saves, `--goal`). `python3 -I tools/run_tests.py rustrun` (in CI) proves Python and Rust agree: golden transcripts, error cases, ~1,200 damaged programs, `test` reports, save files, `graph` JSON, `format`/`fix` output and goal search. A language change must be made in BOTH implementations (Python `proto/ley_proto/`, Rust `core/src/`) or `rustrun` fails. Known difference: Rust whole numbers are 64-bit (overflow is an error), Python's are unbounded.

## Determinism rules (the language must be deterministic first)

- Never depend on dict/set hash order: sets are `OSet` (insertion order). `tools/run_reference.py` re-runs every example under four Python hash seeds.
- Random: one stream per name (`player`, `director`, each `chance` site). Never draw from a shared stream in a data-dependent place.
- One rounding rule (`round_half_away`), `fmt_float` for printing, `%` is floor modulo.
- Name clashes are errors (`check_names`). New builtin names must not collide with ordinary words authors use (`a`, `low`, `high` were renamed for this).
- New safety limits go in `Config` under `[limits]`, with an error that names the setting.
- Any change to printed output needs `--update golden` and a reviewed diff.

## Git

Commit as the owner: name `Clokkehl`, email `105637406+Clokkehl@users.noreply.github.com` (their GitHub noreply address; the plain `noreply@users.noreply.github.com` does not link to their account). Do not add other identities. Do not push without being asked, and never force-push unless the owner asks. The repo uses standard SHA-1 hashes (the first version used SHA-256, which GitHub Actions cannot fetch; never create a repo with `--object-format=sha256`).

## Core rule when expanding the language (from the project owner)

1. Every new feature gets examples under `examples/reference/NN-name/{simple-1,simple-2,simple-3,complex}`, each with a docstring block and a ChoiceScript-equivalent block that is 1:1 where possible and says why not where it is not.
2. When a batch of features is finished, use at least one of them in the full showcase game (`tests/showcase/tideglass`), so it is exercised in a real multi-scene project (the `showcase` suite plays it 300 times).
3. Change Python and Rust together, and prove they agree in `tools/run_tests.py`.

## Built-in names that exist for authors (keep them in both implementations)

- Every entity instance gets a `knows` set; `who_knows`, `tell`; NPC goals via `want_X()` / `do_X()` with `act`, `best_action`, `scores`; achievements via `[achievements]` in `ley.toml` with `achieve`, `achieved`, `achievements`. A new built-in function must be added to `BUILTINS` (Python) and `BUILTIN_NAMES` plus `call_builtin` (Rust), and a helper name in `interp.py` must not collide with an existing `_helper` (a clash once broke `min`/`max`).
- Hub options: `"text" [if|unless C] [needs C] [once]`, or `for each NAME in SOURCE [where C]` above one or more options to generate one per item. `choose(items, question[, labels])` is the menu without a hub.
- The player character: `player Kind` (an instance always named `player`); `sheet()`, `ley run --sheet`, and the `stats` command at the play prompt.
- `ask`, `choose_pronouns`, `sort(by=, reverse=)`, dotted `call alias.scene`.

## Typed input is data (security rule)

Whatever a player types (`ask`, `ask_number`, `ask_text`, save names, `--answer`) is plain text: never evaluate it, never use it as a template, never use it in a file path. Typed answers go through `clean_answer` (Python `interp.py`, Rust `exec.rs`); setup table cells go through `proto/ley_proto/setup.py` / `core/src/setup.rs` (names checked, text escaped); save names go through `slot_path` (letters, digits, `-`, `_`). Keep both in step when adding any new way to type.

## Typo lint

`ley lint PROJECT [--json]` (Python only, like `symbols`/`rename`) reports names defined nowhere (N001), calls to missing scenes/events (N002), setup-table mistakes (N003) and the graph warnings, each with file and line; `undefined_names` in `proto/ley_proto/analysis.py` is deliberately generous (anything bound anywhere counts as defined) and `suite_tools` checks it flags nothing in any example. When you add a new way to bind or declare a name, add it to the known set there. The VS Code extension runs it on open/save (`editors/vscode/lint.js`).

## Setup tables

`setup/*.csv|toml` build entities, rules and config in memory on every load (`proto/ley_proto/setup.py`, `core/src/setup.rs`; change them together). `generated/` is a preview written by `ley build-rules` and is never loaded or fingerprinted. Examples: 86.

## Still open

Range clamp versus warn (PROTOTYPE-NOTES B); (`import`, `ley format` and `ley fix` work: `proto/ley_proto/modules.py`, `formatter.py`); copy-on-assign for collections is not implemented.

## Scene headers
`scene s once`, `scene s always`, `scene s when COND [once]` (head on the scene line or as clause lines). `always` and a bare `once` become `when true` in the parser (not inside a `sequence`). All four parsers must keep doing this; `always` is reserved.
