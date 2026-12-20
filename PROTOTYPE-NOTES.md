# Prototype notes

A Python reference interpreter lives in `proto/`. It exists to **test the language design**, not to be the final implementation (that is the Rust compiler and VM in SPEC §9). Writing it forced a number of small decisions the spec had left open. They are recorded here so you can overrule any of them.

## Try it

```
python3 proto/ley.py run   examples/hollowmere            # random player, prints the story
python3 proto/ley.py run   examples/hollowmere --play     # you choose, by number
python3 proto/ley.py run   examples/hollowmere --seed 5   # same seed, same game
python3 proto/ley.py run   examples/tavern --choices 1,1,2  # scripted choices
python3 proto/ley.py test  examples/hollowmere --runs 300 # many random playthroughs, with a report
python3 proto/ley.py graph examples/hollowmere --out graph.json
```

Needs Python 3.11 or newer and nothing else.

## What works

Everything in the two examples: scenes with `when`, `priority`, `once`, `takes` and parameters; `call`, `return`, `continue`, `hub` (with `if` guards), `first_time`/`else`, `finish_game`, `force next`; entities, traits, inheritance, instances; rules with `every ... for each` and `on event`; relations with `related()`; ranges; text variants (`random`, `cycle:`, `stick:`) and `{if ...}` text; lists, sets, maps and tuples with their methods; the text, maths, dice and time functions from STDLIB; friendly "did you mean" errors; `ley test` and `ley graph`. Same seed gives the same game.

## Decisions I made (please overrule any)

| # | Question | What the prototype does |
|---|---|---|
| 1 | Order rules run in on one tick | Highest `priority` first, then declaration order (files read alphabetically). Triggers inside traits and entities run after all named rules, instance by instance, in declaration order. |
| 2 | When do tick rules run? | Once per tick that passes, after the tick number goes up. Not at tick 0. Events fired by a rule are handled straight after that rule. |
| 3 | What does a scene cost? | 1 tick by default, or its `takes`. A `takes` line inside a scene or hub option **adds** to that. A scene that is `call`ed costs **0** by default, as SPEC §6.1 says; an explicit `takes` (including `takes 0`) always applies. |
| 4 | `return` / `continue` | `return` ends the scene it is in (a called scene returns to its caller). `continue` ends the whole chain and goes back to the director. A scene that runs off its end is treated as `continue` and gets warning F007. |
| 5 | Hubs | A hub repeats until an option runs `return` or `continue`. An option with neither goes back to the menu. More than 500 repeats is an error. |
| 6 | Ranges (`int[0..100]`) | Going outside the range **warns (T010) and keeps the value**; it does not clamp. See open question B. |
| 7 | Time unit plurals | `takes 2 days` and `takes 2 day` both work. |
| 8 | `ley.toml` | Must be in the project folder. (The tavern example had it in the repo root, so `every day` failed; fixed.) |
| 9 | `force next` | Off unless `allow_force = true` under `[project]`. Error message says so. |
| 10 | Unknown names | Reading or assigning a name that does not exist is an error with "did you mean". |
| 11 | `first_time` | Remembered per place in the code, per scene. |
| 12 | Director ties | If several scenes share the top priority, one is chosen with the seeded `director` random stream. |

## Added later

- **Named game clock.** `day` (or whatever `[time] tick` is) reads the time; it starts at 1. `tick()` is kept as an expert alias. See SPEC decision 41.
- **`whenever`, `modifier`, `on event` scenes, `sequence`** and the structures `stack`, `queue`, `deque`, `pqueue`, `counter`, `grid` now run. Decisions I made:
  - `whenever` is checked at **settle points** (after each hub choice, scene, tick's rules, event) and repeats until nothing new fires (cap 100 rounds). It is **edge-triggered**, and conditions already true at the start do not fire.
  - Rule bodies run at once; triggered **scenes queue** and play when the current scene ends, best priority first, **before time moves on**, and cost 0 unless they say `takes`.
  - A modifier changes what a value **reads as**; assignments (including `+=`) work on the **base**. Conditions inside modifiers see base values. Order: `priority` high to low, then declaration order.
  - Sequence scenes become eligible in order; each plays once; no F007 warning for running off the end.
- **Sets** print in sorted order in the prototype (the spec says insertion order; Python sets do not keep it).
- **Reference examples:** [examples/reference](examples/reference) has a simple and a complex example of every feature, all checked by `tools/run_reference.py`.

## What the test tool found in my own examples

This is the point of the exercise. `ley test` found real problems within minutes:

- **Tavern dead end (fixed).** 74% of random players left the tavern before learning about the north road and then had no scene to play (`stuck`). I added two scenes so they can walk back in.
- **Tavern soft-lock (left in).** After the fix, about 13% of runs are `runaway`. The hunger rule slowly lowers Maren's trust, and a player with no gold left can never raise it again, so they loop between the street and the tavern. I left this in because it is a good example of what the tester should catch. See suggestion 1.
- **Hollowmere ending balance.** A random player gets "Thaw" about 65% of the time and "Hard Winter" about 35%. "The Long Hunger" is **never reached**: the `eating` rule keeps hunger low while grain lasts, and a random player rarely runs the grain out early enough. The tester lists it under "Never reached", which is the right behaviour. Either the ending needs a way in, or the threshold is too high. That is a writing decision for you.

## Gaps (not built yet)

- Collections are shared, not **copied on assignment** as the spec says, so `b = a` makes two names for one list.
- Ranges (`int[0..100]`) are checked on entity fields and relations, not on plain global variables.
- `import` is parsed but not run.
- `sort(by=...)`, `import`, and `sequence` blocks are parsed but only lightly exercised.
- Types are read but **not checked**; only ranges are enforced. The type checker is a separate job.
- Saves are replay files (seed + choices + option texts); they migrate by option text (`[renamed]`), and there are no full-state snapshots. `ley build-rules` reads `setup/` tables (CSV/TOML) into entities, rules and config.
- The graph is an approximation: it matches fields by name (`.hunger`), not by which character, so two characters with the same field name look linked.
- `ley test` uses a random player. A smarter player (greedy, or "try every option once") would find more.

## Open questions this raised

**A. (Settled.)** A called scene costs 0 by default; any scene can set its own cost, including 0.

**B. Should a range clamp?** `mood -= 10` at mood 5 gives -5, which is a warning today. Clamping is friendlier and what most authors expect; the warning is safer for catching mistakes. A middle way: clamp and tell the author once in `ley test`.

## Suggestions for the spec

1. **Detect "no progress".** `ley test` should report a run as *looping* when the same few scenes repeat while no variable changes, instead of waiting for a scene cap. It would label the tavern soft-lock precisely.
2. **A "never reached" report** is already the most useful output. Make it a documented, first-class part of `ley test`, with the reason ("its `when` needs `hunger > 12`, and no scene or rule can push it past 6").
3. **Add an explicit `ending` check** so that `ley test` can say which endings are unreachable by *any* path, not just by random play.


## Added after the first reference set

- `fire ... after N unit`, `fire ... at day N`, and `after N unit` blocks, held in one due-list.
- `lasting` and `until` temporary effects, read on top of the base value like modifiers.
- `cooldown`, `chance` on scenes and rules; `every day, chance 10%`.
- `where` on `for each`, queries as function arguments (`count`, `any`, `all`, `none`, `max`, `min`, `sum`, `average`, `median`, `sorted`), list comprehensions, ranges (`1..5`), `a if c else b`, and `a ?? b` (missing items only).
- `repeat`, `while`, `stop`, `skip`; `unless` (statement, scene condition, hub option); `gains`/`loses`/`gain`/`lose`.
- Random curves, text helpers, pronouns (`pronouns` field), `.times/.last/.since`, `tag` and `scenes()`, `check` and `check_chance`, `todo`.
- `ley test --goal ending:NAME|scene:NAME|tag:NAME` (a search over choices, with the rest of each path decided by the seeded player).
- Suggestions S001 to S004, T020 (unknown tag), N001 (todo).

### What the work found

- Always taking the first hub option loops forever (hub guard at 500). The goal search therefore finishes each path with the seeded player.
- The scene-header `unless` and the `unless` statement looked the same at the top of a scene: fixed with one rule (an indented block under it makes it a statement).
- `todo` became a reserved word and broke an old example that used it as a variable name; the example was renamed (reserved words are reserved everywhere).
- Gained traits are tracked per object; their rules run after the kind's own.
