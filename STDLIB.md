# Ley: Standard Library (Draft v0.1)

Status: first draft. This version covers **data structures**. Text functions, maths and dice and randomness are still to be written (§9).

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
| `xs.sort()` / `xs.sort(by=...)` | Sort in place; the sort is stable. |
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

## 9. Not yet written

- **Text functions:** `upper`, `lower`, `length`, `join`, `split`, `replace`, `starts_with`, `trim`, number formatting.
- **Maths:** `min`, `max`, `clamp`, `abs`, `round`, `floor`, `sum`, and `random_int`.
- **Dice and randomness:** `roll(2, 6)`, `chance(0.25)`, weighted picks, and which random stream each uses (SPEC §8).
- **Time:** reading the current tick, day and unit values.
- **Built-in `related(relation, thing)`** (SPEC §6.3), which returns a map of everyone related to a thing and their value.

## 10. Open questions

1. Whether `sort(by=...)` takes a function or a field name (or both).
2. Whether a `priority queue` should support changing an item's priority after adding it.
3. Whether maps may be iterated while being changed (current proposal: no, an error).
4. A maximum size for collections, to protect the browser and save files from runaway growth (proposal: a project-wide limit in `ley.toml`, high by default).
