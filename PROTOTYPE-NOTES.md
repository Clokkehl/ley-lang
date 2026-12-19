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
| 3 | What does a scene cost? | 1 tick by default, or its `takes`. A `takes` line inside a scene or hub option **adds** to that. **Called scenes also cost 1 by default** (that is why `talk_maren` says `takes 0 ticks`). See open question A. |
| 4 | `return` / `continue` | `return` ends the scene it is in (a called scene returns to its caller). `continue` ends the whole chain and goes back to the director. A scene that runs off its end is treated as `continue` and gets warning F007. |
| 5 | Hubs | A hub repeats until an option runs `return` or `continue`. An option with neither goes back to the menu. More than 500 repeats is an error. |
| 6 | Ranges (`int[0..100]`) | Going outside the range **warns (T010) and keeps the value**; it does not clamp. See open question B. |
| 7 | Time unit plurals | `takes 2 days` and `takes 2 day` both work. |
| 8 | `ley.toml` | Must be in the project folder. (The tavern example had it in the repo root, so `every day` failed; fixed.) |
| 9 | `force next` | Off unless `allow_force = true` under `[project]`. Error message says so. |
| 10 | Unknown names | Reading or assigning a name that does not exist is an error with "did you mean". |
| 11 | `first_time` | Remembered per place in the code, per scene. |
| 12 | Director ties | If several scenes share the top priority, one is chosen with the seeded `director` random stream. |

## What the test tool found in my own examples

This is the point of the exercise. `ley test` found real problems within minutes:

- **Tavern dead end (fixed).** 74% of random players left the tavern before learning about the north road and then had no scene to play (`stuck`). I added two scenes so they can walk back in.
- **Tavern soft-lock (left in).** After the fix, about 13% of runs are `runaway`. The hunger rule slowly lowers Maren's trust, and a player with no gold left can never raise it again, so they loop between the street and the tavern. I left this in because it is a good example of what the tester should catch. See suggestion 1.
- **Hollowmere ending balance.** A random player gets "Thaw" about 65% of the time and "Hard Winter" about 35%. "The Long Hunger" is **never reached**: the `eating` rule keeps hunger low while grain lasts, and a random player rarely runs the grain out early enough. The tester lists it under "Never reached", which is the right behaviour. Either the ending needs a way in, or the threshold is too high. That is a writing decision for you.

## Gaps (not built yet)

- `stack`, `queue`, `deque`, `pqueue`, `counter` and `grid` have no constructors or methods yet. `list`, `set`, `map`, `tuple` do. (STDLIB §7 gives method names; it does not yet say how you create an empty one, other than `stack()`.)
- `sort(by=...)`, `import`, and `sequence` blocks are parsed but only lightly exercised.
- Types are read but **not checked**; only ranges are enforced. The type checker is a separate job.
- No save and load, and no `ley format` / `ley fix` / `ley build-rules`.
- The graph is an approximation: it matches fields by name (`.hunger`), not by which character, so two characters with the same field name look linked.
- `ley test` uses a random player. A smarter player (greedy, or "try every option once") would find more.

## Open questions this raised

**A. Should a called scene cost a tick by default?** Today it does, so a conversation costs a day unless the author writes `takes 0 ticks`. I think a called scene should cost **0** by default, and only scenes the director picks should cost 1. That matches how authors think ("talking is free, sleeping is not"). Say the word and I will change SPEC §6.1.

**B. Should a range clamp?** `mood -= 10` at mood 5 gives -5, which is a warning today. Clamping is friendlier and what most authors expect; the warning is safer for catching mistakes. A middle way: clamp and tell the author once in `ley test`.

## Suggestions for the spec

1. **Detect "no progress".** `ley test` should report a run as *looping* when the same few scenes repeat while no variable changes, instead of waiting for a scene cap. It would label the tavern soft-lock precisely.
2. **A "never reached" report** is already the most useful output. Make it a documented, first-class part of `ley test`, with the reason ("its `when` needs `hunger > 12`, and no scene or rule can push it past 6").
3. **Add an explicit `ending` check** so that `ley test` can say which endings are unreachable by *any* path, not just by random play.
