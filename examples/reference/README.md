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

Not covered yet because the prototype does not run them: `import`, and the tools `ley format`, `ley fix`, `ley build-rules` (see [PROTOTYPE-NOTES.md](../../PROTOTYPE-NOTES.md)). For a full small game, see [hollowmere](../hollowmere).
