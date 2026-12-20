# Ley: Standard Library (Draft v0.1)

Status: first draft. Covers data structures (§1 to §8), text, maths, dice and randomness, time and relations (§9 to §13).

Everything here is part of the language: no import is needed.

---

## 1. Rules that apply to every collection

1. **Deterministic order.** Every collection that can be looped over (`list`, `set`, `map`, `counter`, `grid`, queues) has a fixed, documented order, never one that depends on memory or hashing. A game with the same seed always loops in the same order, which is what makes playthroughs reproducible.
2. **Values, not shared handles.** Assigning a collection to another variable, or passing it to a function, gives that variable its own copy. Changing one never changes the other. (The compiler copies lazily, so this is cheap.) This avoids the classic "I changed one list and another changed too" mistake.
3. **Everything saves.** Every collection, and every `record`, is saved and loaded with the game with no extra work.
4. **Typed when you want.** `list[int]` and so on are optional (gradual typing). An untyped `[]` is inferred from what is put in it.
5. **Full-word names.** Methods are written out: `append`, `enqueue`, `pop_front`.
6. **`length(x)`** works on any collection and on text. `x in c` and `x not in c` work on every collection that can hold things (for a `map`, it tests keys).
7. **Out-of-range and missing items are errors that say so**, with the line and what was asked for. Nothing silently returns "nothing". Where a missing item is normal, the method takes a default (`m.get("x", 0)`).

## 2. Overview

| Type | Holds | Order | Literal / constructor |
|---|---|---|---|
| `list[T]` | items in a row, by position | insertion order | `[1, 2, 3]` |
| `tuple` | a fixed group of mixed values | as written | `(1, "a")` |
| `set[T]` | unique items | insertion order | `{1, 2}` or `set()` |
| `map[K, V]` | key and value pairs (a hash map) | insertion order of keys | `{"a": 1}` or `{}` |
| `stack[T]` | last in, first out | newest first | `stack()` |
| `queue[T]` | first in, first out | oldest first | `queue()` |
| `deque[T]` | add or remove at both ends | front to back | `deque()` |
| `pqueue[T]` | best item first (a priority queue) | by priority, ties by arrival | `pqueue()` |
| `counter[T]` | how many times each item occurs (a bag) | first-seen order | `counter()` |
| `grid[T]` | a 2D board of cells | row by row | `grid(width, height, fill)` |
| `record` | a named bundle of fields (a struct) | declared order | `Point(x=1, y=2)` |

`{}` is an empty **map**; an empty set is `set()`.

## 3. `list[T]`

Indexing starts at 0. Negative indexes count from the end (`xs[-1]` is the last item). Slices work: `xs[1:3]`, `xs[2:]`, `xs[:2]`.

| Operation | Does |
|---|---|
| `xs[i]`, `xs[i] = v` | Read or set by position. |
| `xs.append(v)` | Add to the end. |
| `xs.insert(i, v)` | Add at position `i`. |
| `xs.extend(other)` | Add all of another list. |
| `xs.pop()` / `xs.pop(i)` | Remove and give back the last item / the item at `i`. |
| `xs.remove(v)` | Remove the first item equal to `v`. |
| `xs.clear()` | Empty it. |
| `xs.index_of(v)` | Position of the first match (an error if absent). |
| `xs.count(v)` | How many equal `v`. |
| `xs.sort()` / `xs.sort(by="field")` / `xs.sort(reverse=true)` | Sort in place; the sort is stable. `by=` is the name of a field (text) that every item has: characters, places or maps. |
| `xs.reverse()` | Reverse in place. |
| `xs.shuffle()` | Shuffle using the game's seeded randomness. |
| `xs.pick()` | One item chosen by seeded randomness. |

Time: reading or setting by position and `append` are quick; `insert`, `remove` and `pop(i)` take longer on big lists.

## 4. `tuple`

A fixed group of values, possibly of different types: `(1, "a")`, type `(int, text)`. Cannot be changed after it is made. Read by position (`t[0]`) or unpack:

```
name, age = pair
for each key, value in prices.items()
  "{key} costs {value}."
```

## 5. `set[T]`

Unique items. Membership is quick.

| Operation | Does |
|---|---|
| `s.add(v)` | Add if not already there. |
| `s.remove(v)` | Remove; an error if absent. `s.discard(v)` removes quietly. |
| `v in s` | Is it there? |
| `a.union(b)`, `a.intersect(b)`, `a.minus(b)` | Combine; each gives a new set. |
| `a.is_subset(b)` | Is every item of `a` in `b`? |
| `s.pick()` | One item by seeded randomness. |

## 6. `map[K, V]` (hash map)

Keys must be `int`, `text`, `bool`, a `tuple` of those, an enum value, or an entity instance. (Lists, sets and maps cannot be keys because they can change.) Order is the order keys were first added; setting an existing key keeps its place.

| Operation | Does |
|---|---|
| `m[k]` | Read; an error if the key is missing. |
| `m[k] = v` | Set or add. |
| `m.get(k, default)` | Read, with a default if missing. |
| `m.remove(k)` | Remove a key; an error if absent. `m.discard(k)` removes quietly. |
| `k in m` | Is the key there? |
| `m.keys()`, `m.values()`, `m.items()` | Lists of keys, values, or `(key, value)` tuples. |
| `m.merge(other)` | Copy in the pairs of another map; its values win. |
| `m.clear()` | Empty it. |

## 7. Stacks, queues, double-ended queues, priority queues

| Type | Add | Take | Look without taking | Notes |
|---|---|---|---|---|
| `stack[T]` | `push(v)` | `pop()` | `peek()` | last in, first out |
| `queue[T]` | `enqueue(v)` | `dequeue()` | `peek()` | first in, first out |
| `deque[T]` | `push_front(v)`, `push_back(v)` | `pop_front()`, `pop_back()` | `peek_front()`, `peek_back()` | both ends |
| `pqueue[T]` | `push(v, priority)` | `pop()` | `peek()` | **highest priority first**, like scene priority; equal priorities come out in the order they went in |

All four also have `is_empty()`, `clear()` and `length(x)`. Taking from an empty one is an error; check `is_empty()` first, or use `pop_or(default)` / `dequeue_or(default)`.

## 8. `counter[T]`, `grid[T]`, `record`

**`counter[T]`** (a bag): counts how many times each item appears.

| Operation | Does |
|---|---|
| `c.add(v)` / `c.add(v, n)` | Add one, or `n`, of `v`. |
| `c.remove(v)` / `c.remove(v, n)` | Take away one, or `n`; the count never goes below 0. |
| `c.count(v)` | How many of `v` (0 if none). |
| `c.total()` | How many items in all. |
| `c.most_common(n)` | The `n` most frequent, as `(item, count)` tuples; ties in first-seen order. |

**`grid[T]`**: a board for maps, tile games and puzzles. Positions start at `0, 0` in the top-left.

| Operation | Does |
|---|---|
| `grid(w, h, fill)` | Make a `w` by `h` grid with every cell set to `fill`. |
| `g[x, y]`, `g[x, y] = v` | Read or set a cell; out of bounds is an error. |
| `g.width()`, `g.height()` | Size. |
| `g.in_bounds(x, y)` | Is this a real cell? |
| `g.neighbours(x, y)` | The adjacent cells' positions, as `(x, y)` tuples (4-way; `neighbours(x, y, diagonals=true)` for 8-way), in row order. |
| `g.fill(v)` | Set every cell. |

**`record`**: plain data with no rules. It differs from an `entity` in that it has no traits, no rules and no sharing; it is copied like any value.

```
record Point
  x: int
  y: int = 0

p = Point(x=3)
p.y = 7
```

Use an `entity` for things in the world that rules act on; use a `record` for plain bundles of data (a map coordinate, an inventory entry, a dialogue line).

## 9. Text

Text is a sequence of characters. Indexes and slices work like lists (`name[0]`, `name[1:4]`). Text cannot be changed in place; every function gives a new value.

| Function | Does |
|---|---|
| `length(s)` | Number of characters. |
| `upper(s)`, `lower(s)`, `capitalize(s)` | Change case. |
| `trim(s)` | Remove spaces at both ends. |
| `replace(s, old, new)` | Replace every occurrence. |
| `starts_with(s, part)`, `ends_with(s, part)` | Test the beginning or end. |
| `split(s, sep)` | A list of pieces. `split(s)` splits on spaces. |
| `join(items, sep)` | Join a list of text with a separator. |
| `text(x)` | Turn any value into text (`text(5)` is `"5"`). |
| `int(s)`, `double(s)` | Read a number from text; an error that names the text if it is not a number. |
| `a + b`, `s * 3` | Join; repeat. |
| `part in s` | Is `part` somewhere in `s`? |

Numbers shown inside `{ }` are formatted plainly: whole numbers without a point, decimals up to 6 significant digits, `true` and `false` in lower case.

## 9b. Text helpers

| Call | Gives |
|---|---|
| `plural(n, "coin")` | `coin` for 1, else `coins` (`ies` after a consonant + `y`, `es` after `s x z ch sh`). `plural(n, "mouse", "mice")` for irregular ones |
| `article("apple")`, `the("king")` | `an apple`, `the king` (`an` before vowel sounds; `a user`, `an hour`) |
| `join_and(list)`, `join_or(list)` | `a, b and c`; `a, b or c`; one item alone; nothing for an empty list |
| `words(n)`, `ordinal(n)` | `forty-two`; `22nd` |
| `capitalize(text)` | first letter capital |

**Pronouns.** A kind with a `pronouns` field (`"she/her"`, `"he/him"`, `"they/them"`, `"it/its"`, or five forms like `"xe/xem/xyr/xyrs/xemself"`, plus a sixth part `/plural` such as `"xe/xem/xyr/xyrs/xemself/plural"` when the pronoun takes plural verbs like "they are") gets `n.they n.them n.their n.theirs n.themself` and the verb helpers `n.are n.were n.have n.does n.s` (`walk{n.s}`). A capital first letter gives a capital (`n.They`). A field with the same name hides the helper.

## 9c. History, tags and skill checks

- Every scene, event and rule has `.times` (how often), `.last` (the clock value it last happened, 0 if never) and `.since` (clock units ago). Scenes also have `.tags`.
- `scenes("romance")` lists every scene with that tag; `scenes()` lists them all.
- `check_chance(skill, difficulty)` is a whole percentage (5 to 95). Linear by default: `50 + (skill - difficulty) * 5`. `[checks] model = "d20"` in `ley.toml` uses "d20 + skill >= difficulty". A list as the skill means best-of. `bonus=2` adds to the skill. `check(...)` rolls it with the `dice` stream.

## 10. Maths

| Function | Does |
|---|---|
| `min(a, b)`, `max(a, b)` | Smaller or larger. Also work on a list: `max(prices)`. |
| `clamp(x, low, high)` | Keep `x` between `low` and `high`. |
| `abs(x)` | Without the minus sign. |
| `round(x)`, `floor(x)`, `ceil(x)` | Round to the nearest, down, or up. Give an `int`. |
| `sum(items)` | Add up a list. |
| `sqrt(x)`, `pow(x, y)` | Square root; power. |
| `x % y` | Remainder after dividing. |

`/` always gives a `double` (`7 / 2` is `3.5`). To divide and keep a whole number, write `floor(7 / 2)`. Mixing an `int` and a `double` gives a `double`. Dividing by zero is an error that names the line.

## 10c. Asking about groups (queries)

A **query** is `n in Npc where n.mood < 20`, optionally with `by n.mood`. It is only allowed as an argument to a function or after `for each`, never as a bare value (use a list comprehension to keep the results: `sad = [n.name for n in Npc where n.mood < 20]`).

| Call | Gives |
|---|---|
| `count(q)` | how many (for a list, its length) |
| `any(q)` / `none(q)` | is there at least one / are there none |
| `all(q)` | does **every** item pass. `all(n in Npc where n.trusted)` is true when no one is left out |
| `max(q)`, `min(q)` | the biggest or smallest. With `by`, the **item** itself (first wins a tie); without, the value. `max(xs, default=0)` for an empty one |
| `sum(q)`, `average(q)`, `median(q)` | maths over numbers. `average(xs, default=0)` |
| `sorted(q)` | sorted list. With `by`: sorted by that key (stable). `reverse=true` for biggest first |

An empty query where an answer is needed (`max` of nothing) is a **missing item** error, which `??` or `default=` can answer. Nothing silently returns "nothing".

`for each n in Npc where n.mood < 20` and `[n.name for n in Npc where ...]` use the same `where`.

## 10b. Percentages

| You write | It means |
|---|---|
| `25%` | The number 0.25. |
| `25% of base` | A quarter of `base`: a flat amount you can use anywhere (`gold -= 25% of base`). |
| `gold -= 10%` | Take away 10% of what `gold` is right now. |
| `gold += 10%` | Add 10% of what `gold` is right now. |
| `gold -= 10` | Take away a flat 10. |
| `chance(30%)` | `true` three times in ten. |

Whole-number variables are rounded to the nearest whole number after a percentage change (189.0 becomes 189, 4.5 becomes 5). Percentages work on map entries too: `stores["grain"] -= 10%`.

## 11a. Random curves

All use only the seeded `dice` stream, so a seed always replays the same way.

| Call | Shape | Use it for |
|---|---|---|
| `rand(low, high)` | flat: every whole number equally likely (a double if either end is a double) | "anything goes" |
| `bell(low, high)` | bell curve, middle most common, always inside the range | natural spread |
| `normal(mean, spread)` | bell curve around a mean; can wander outside, rarely | heights, prices |
| `poisson(average)` | how many events in a period (0, 1, 2, ...) | raids per week |
| `exponential(average)` | how long until the next event (a double) | waiting times |
| `triangle(low, high, likeliest)` | mostly near `likeliest` | rough estimates |
| `rand_low(low, high)`, `rand_high(low, high)` | the lower / higher of two flat rolls | leaning results |

## 11. Dice and randomness

All randomness comes from the project seed, in three separate streams (SPEC §8): scene tie-breaks, text variants, and the dice below. Rolling a die never changes which scene is picked.

| Function | Does |
|---|---|
| `roll(count, sides)` | Roll `count` dice with `sides` sides and add them: `roll(2, 6)` is 2 to 12. |
| `random_int(low, high)` | A whole number from `low` to `high`, both included. |
| `chance(p)` | `true` with probability `p`. Write it as a percentage: `chance(25%)` (the same as `chance(0.25)`). |
| `weighted_pick(map)` | Pick a key, where each value is its weight: `weighted_pick({"flee": 1, "fight": 3})`. |
| `xs.pick()`, `s.pick()` | One item from a list or set (STDLIB 3, 5). |
| `xs.shuffle()` | Shuffle a list in place. |

A skill check, written the plain way:

```
if roll(2, 6) + skill >= 10
  "You pick the lock."
else
  "The lock holds."
```

The tester replays dice exactly, so a failed check can be reproduced from the seed.

## 12. Time and relations

**Time** (SPEC §6.1). The game clock is named after your tick. If `ley.toml` says `tick = "day"`, the clock is called `day`; with `tick = "turn"`, it is `turn`. You just use it like a number:

```
"Day {day} of the winter."
when day > 20
```

| You write | Means |
|---|---|
| `day` (or whatever your tick is called) | The current day. Starts at **1**; set `start = 0` under `[time]` if you prefer to count from 0. Read-only: time moves by itself, or with `takes`. |
| `elapsed("week")` | Whole weeks that have passed (with `week = 7` in `ley.toml`). |
| `every_nth(5)` | `true` on day 5, 10, 15, and so on (a calendar position). `every 5 days` is different: it fires 5 days after it last fired (days 6, 11, ...). |
| `tick()` | The raw count of ticks that have passed (0 at the start). An expert's alias; most authors never need it. |

If you never name your tick, the clock is simply called `tick`.

**Relations** (SPEC §6.3).

| Function | Does |
|---|---|
| `related(relation, thing)` | A map from every other thing on the other side of the relation to its value, for `thing`. |
| `relation[a, b]` | The value for one pair. |

`related(regard, maren)` returns a map of everyone Maren has a value for, with that value, in a fixed order. Typical use:

```
for each other, value in related(trust, barkeep).items()
  if value > 60
    "{other.name} is someone {barkeep.name} trusts."
```

For a `symmetric` relation, `related(r, x)` includes everyone `x` is related to either way. For a relation between two different types, `related(r, x)` looks from the first type to the second.

## 13. Conversion and checking

| Function | Does |
|---|---|
| `type_of(x)` | The type as Ley names it: `int`, `double`, `text`, `bool`, `list`, `map`, `set`, `tuple`, `percent`, `nothing`; a character gives its kind and an enum value its enum. |
| `assert(condition, message)` | Stops the game with `message` if the condition is false. Used in tests; the tester reports it. |

## 13c. The player character

A game has at most one player character, and it is special. Declare it with the word `player` and a kind you wrote:

```
entity Hero
  name: text
  pronouns: text = "they/them"
  strength: int[0..10] = 3
  skills: map[text, int] = {"lockpick": 2}
  inventory: set[text] = set()

player Hero
  name = "You"
```

The instance is always called `player` (`Hero player` means the same thing). Write `player.strength`, `player.inventory gains "lamp"`, `{player.name}` and `{player.they}` anywhere. Stats, skills and inventory are ordinary fields: use numbers with ranges for stats, a map for skills and a set or list for the inventory.

- `sheet()` gives the player's character sheet as text (`sheet(ann)` does the same for anyone): the name and kind, then every field in the order the kind declares them, with ranges shown, and collections written out (`inventory: lamp, rope`; `(nothing)` when empty). Use it as a "Stats" scene: `"{sheet()}"`.
- `ley run PROJECT --sheet` prints the sheet after the game. While playing (`--play`), type `stats` (or `sheet` or `inventory`) at the choice prompt to see it without losing your place.
- `choose_pronouns()` and `choose_pronouns("question")` work on the player.

## 13a. Asking the player to type, and picking pronouns

- `ask("question")` or `ask("question", ["sample", "sample"])` shows the question, waits for a typed line and gives it back as text. The answer is only a value: it is never read as a template or as code. Empty answers are asked again in live play.
- A saved game stores the answers next to the choices (`"answers"` in the save file), so loading it gives the same name. `ley run --answer "Mara"` supplies answers ahead of time (repeat the flag for several questions).
- Automatic players (`ley test`, `--every-option`, `--choices` without `--answer`) answer with one of the samples, chosen by the seeded `player` random stream. With no list the samples are Alex, Sam, Robin and Jo.
- `choose_pronouns(who)` or `choose_pronouns(who, "question")` shows a menu: she/her, he/him, they/them, Something else. "Something else" asks for five forms (add `/plural` for plural verbs) and asks again until they parse. The choice is stored in `who.pronouns`, and `who`'s kind must have a `pronouns` field. It gives the chosen text.

**Choosing from your own data.** A hub can build its options from a list, set or kind: put `for each NAME in SOURCE [where COND]` in the hub, and indent the option(s) under it. There is one option per item (in the order of the source); the name is usable in the option's text, `if`, `needs`, `hint` and body. `once` hides only the item that was picked. The source is read again each time the hub is shown.
```
hub
  for each d in District where d.open
    "{d.name}" needs you.gold >= d.fee once
      you.district = d
      return
```
`choose(items, "question")` is the one-line form: it shows the question and a menu and gives back the picked item. Items are text, or characters/places with a `name` field; a third list gives your own labels. `you.home = choose([d for d in District], "Where were you born?")`.

## 13b. Who knows what, NPC goals, achievements

**`knows`.** Every entity instance has a `knows` set with nothing to declare (unless the entity declares its own field called `knows`). Facts are plain values, usually text.
- `ann.knows gains "the code"`, `ann.knows loses "the code"`, `"the code" in ann.knows`.
- `who_knows(fact)` gives a list of everyone who knows it, in the order the characters are written.
- `tell(speaker, listener, fact)` teaches the listener the fact if the speaker knows it. It gives `true` only if the listener learned something new.

**NPC goals.** A character wants things by having functions named `want_X()` and `do_X()` (on the entity or on a trait it has). `want_X()` gives a number (higher is stronger; 0 or less means "not now"). `do_X()` does it. A `want_` with no matching `do_` is an error.
- `act(who)` runs the action with the highest positive score and gives its name (`"X"`), or `""` if nothing is wanted. Ties go to the name that comes first alphabetically, so it is deterministic.
- `best_action(who)` names the winner without doing it. `scores(who)` gives `[(name, score), ...]` sorted by name.

**Achievements.** Declare them in `ley.toml`:
```
[achievements]
rich = "Pick up the gold"
```
- `achieve("rich")` unlocks it, prints `** Achievement unlocked: rich - Pick up the gold`, and gives `true`. A second call gives `false` and prints nothing.
- `achieved("rich")` is `true` once it is unlocked. `achievements()` lists the unlocked ones in order. An unknown name is an error with "did you mean".
- Unlocks belong to one playthrough and are part of the replayed save. `ley test` lists how many playthroughs unlocked each one, and which nobody did.

## 14. Open questions

1. Whether `sort(by=...)` takes a function or a field name (or both).
2. Whether a `priority queue` should support changing an item's priority after adding it.
3. Whether maps may be iterated while being changed (current proposal: no, an error).
4. A maximum size for collections, to protect the browser and save files from runaway growth (proposal: a project-wide limit in `ley.toml`, high by default).


## 13d. Typed numbers, pages, labels, restart

| Function | What it does |
|---|---|
| `ask_number("question", lo, hi)` | Asks until the player types a whole number from `lo` to `hi`; returns it. Automatic players answer `lo`, the middle or `hi`. |
| `ask("question", samples, allow_blank=true)` | Like `ask`, but an empty answer is allowed. |
| `picked()` | The label (`"text" as label`) of the option last picked, or `""`. |
| `picked_number()` | The position (1, 2, 3...) of the option last picked. |
| `checkpoint("name")` | Marks a point the player can return to with `back NAME`; calling it again with the same name moves the point. |
| `restart_game()` | Ends the run with ending `(restart)`; a human player starts again, automatic runs stop. |

`pause` and `pause "Button"` are statements, not functions (see GRAMMAR).

## 13e. Logs, enum steps, text forms

| Function | What it does |
|---|---|
| `log(x)` / `log(x, base)` / `ln(x)` | Logarithms (base 10, any base above 1, natural). |
| `next_value(v)` / `previous_value(v)` | The next / previous value of an enum, wrapping around. |

Text forms: `{bold: ...}`, `{italic: ...}`, `{link: words | address}`, `{option n: a|b|c}`, `{once: ...}`.

Percent changes: `x gains 20% toward T`, `x loses 20% toward T`, `toward max`, `toward min`; `percent_mode = "fairmath"` in `[project]`.

## 13f. Stats screens, bars, achievement points

| Function | What it does |
|---|---|
| `bar(value, most)` / `bar(value, most, width)` | A text bar such as `[####------]`. |
| `achievement_points()` | The points of the achievements unlocked so far (`[achievements.name] points = 10`). |

`fn stats_screen(who)` (one parameter, returns text) is shown by `sheet()` and the `stats` command instead of the plain sheet.
