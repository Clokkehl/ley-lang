# Reference examples

One **simple** and one **complex** example of every feature in Ley, each a small project you can run:

```
python3 proto/ley.py run examples/reference/10-lists/simple
python3 proto/ley.py run examples/reference/25-triggers/complex
python3 tools/run_reference.py            # checks all of them: parse, play to an ending, replay identically
```

Every example file ends with a comment block showing the same thing in ChoiceScript (untested, from its documented syntax; where ChoiceScript has no equivalent, it says so).

Each folder is a whole project (every `.ley` file in it belongs together). The comments in the files explain each line. Read the **simple** one first.

| # | Feature | What it shows |
|---|---|---|
| 01 | [scenes](01-scenes) | `when`, `priority`, `once`, `takes`, scenes with values, call-only scenes |
| 02 | [hubs](02-hubs) | menus, `if` on an option, `hint` flavour text, time cost on a choice |
| 03 | [flow](03-flow) | `call`, `return`, `continue`, `finish_game`, `force next` |
| 04 | [first_time](04-first-time) | text or steps that happen only the first time |
| 05 | [variables and types](05-variables-types) | `int`, `double`, `bool`, `text`, ranges, optional typing, unpacking |
| 06 | [text](06-text) | `{ }` values, `{a|b|c}`, `cycle:`, `stick:`, `{if ...}` chains, escapes |
| 07 | [operators and comments](07-operators-comments) | maths, comparisons, `and`/`or`/`not`, `in`, slices, comments |
| 08 | [control](08-control) | `if`/`else if`/`else`, `for each`, `match` |
| 09 | [functions](09-functions) | `fn`, parameters, return values, recursion |
| 10 | [lists](10-lists) | every list operation |
| 11 | [sets](11-sets) | unique items, union, intersect, minus |
| 12 | [maps](12-maps) | key/value (hash map) |
| 13 | [tuples](13-tuples) | fixed groups, unpacking, tuples as keys |
| 14 | [stacks and queues](14-stacks-queues) | `stack`, `queue`, `deque`, `pqueue` |
| 15 | [counters and grids](15-counters-grids) | `counter`, `grid` |
| 16 | [records](16-records) | plain bundles of data |
| 17 | [enums](17-enums) | a fixed set of named choices |
| 18 | [entities and traits](18-entities-traits) | kinds, instances, `is`, `has`, `requires`, functions on kinds |
| 19 | [rules](19-rules) | `every`, `priority`, `for each`, rules on a kind |
| 20 | [events](20-events) | `event`, `fire`, `on event`, scenes started by events |
| 21 | [relations](21-relations) | values between pairs, `symmetric`, `related()` |
| 22 | [time](22-time) | the game clock (`day`), units, `elapsed`, `every_nth`, `takes` |
| 23 | [randomness](23-randomness) | dice, chances, weighted picks, shuffles, seeds |
| 24 | [percentages](24-percentages) | `10%`, `-= 10%`, `% of`, `chance(25%)` |
| 25 | [triggers](25-triggers) | `whenever`: state-based triggers and chain reactions |
| 26 | [modifiers](26-modifiers) | `modifier ... while`: continuous effects |
| 27 | [sequences](27-sequences) | fixed chains of scenes |
| 28 | [projects](28-projects) | several files and folders, `ley.toml` |
| 29 | [after](29-after) | `fire event after 3 days`, `fire event at day 10`, an `after 3 days` block |
| 30 | [lasting](30-lasting) | temporary effects: `lasting 3 days`, `until <condition>` |
| 31 | [cooldown and chance](31-cooldown-chance) | `cooldown 3 days` and `chance 40%` on scenes and rules |
| 32 | [random curves](32-random-curves) | `rand`, `bell`, `normal`, `poisson`, `exponential`, `triangle`, `rand_low`, `rand_high` |
| 33 | [queries](33-queries) | `where`, `by`, `count`, `any`, `all`, `none`, `max`, `min`, `sum`, `average`, `median`, `sorted`, list comprehensions |
| 34 | [gains and loses](34-gains-loses) | `ann gains 10 gold`, `loses 10% mood`, lists, sets, counters, traits |
| 35 | [loops](35-loops) | `repeat`, `while`, ranges `1..5`, `stop`, `skip` |
| 36 | [unless and shorthand](36-unless-shorthand) | `unless`, `a if cond else b`, `a ?? b` |
| 37 | [text helpers](37-text-helpers) | `plural`, `article`, `the`, `join_and`, `join_or`, `words`, `ordinal`, `capitalize` |
| 38 | [pronouns](38-pronouns) | `{n.they}`, `{n.them}`, `{n.their}`, `{n.They}`, `{n.are}`, `{n.s}` |
| 39 | [tags](39-tags) | `tag "romance"`, `scenes("romance")` |
| 40 | [skill checks](40-skill-checks) | `check`, `check_chance`, `bonus=`, best-of lists, the `[checks]` model |
| 41 | [history](41-history) | `.times`, `.last`, `.since` on scenes, events and rules |
| 42 | [todo](42-todo) | `todo "..."` placeholders |
| 43 | [suggestions](43-suggestions) | the checker's shorter-way hints (S001 to S004, T020) |
| 44 | [goal testing](44-goal-testing) | `ley test --goal ending:NAME`, `scene:NAME`, `tag:NAME` |
| 45 | [import](45-import) | `import lib as name`, libraries in `libs/`, nested imports |
| 46 | [format and fix](46-format-fix) | `ley format`, `ley fix` |
| 47 | [needs and once](47-needs-once) | hub options that lock (`needs`) or vanish after use (`once`) |
| 48 | [who knows what](48-who-knows-what) | `knows` on every entity, `who_knows`, `tell` |
| 49 | [NPC goals](49-npc-goals) | `want_X()` / `do_X()`, `act`, `best_action`, `scores` |
| 50 | [achievements](50-achievements) | `[achievements]` in `ley.toml`, `achieve`, `achieved`, `achievements` |
| 51 | [testing tools](51-testing-tools) | `ley words`, `ley test --every-option` |
| 52 | [let (local values)](52-let-locals) | `let x = ...` inside a scene or function |
| 53 | [a or an](53-a-or-an) | `article(word)` by sound; lint S005 for a hard-coded "a" before `{value}` |
| 54 | [grammar](54-grammar) | `grammar` blocks that write varied text; lint S006 suggests them |
| 55 | [grammar weights](55-grammar-weights) | `"text" 30%` odds on grammar alternatives |
| 56 | [ask](56-ask) | `ask("question")` lets the player type a name; saved so replays match |
| 57 | [pronoun picker](57-pronoun-picker) | `choose_pronouns(who)` and custom `/plural` sets |

Not covered yet because the prototype does not run it: the tool `ley build-rules` (see [PROTOTYPE-NOTES.md](../../PROTOTYPE-NOTES.md)). For a full small game, see [hollowmere](../hollowmere).
