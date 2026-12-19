# Ley: Program Model Reference (Draft v0.1)

The **program model** is the set of facts the compiler works out about a game after reading it. The linter, type checker, scene graph, playtester, editor and "did you mean" fixes all ask the same model. Custom lint rules (SPEC §10) are written against it.

This document says what is in the model, how precise each fact is, what shape the graph output takes, and which words a custom rule may use. It is for tool builders and for team leads who write rules. Story authors never need it.

---

## 1. Principles

1. **One model, many readers.** Everything in the tooling reads from this model. Nothing re-parses source on its own.
2. **Read-only.** A query cannot change the game. Changes are made through *fixes* (§9), which are previewed edits.
3. **Every item has a stable id and a source location** (file, line, column). Ids come from names, so `scene:tavern_arrival` stays the same when a file is reformatted.
4. **Honest about certainty.** Static analysis cannot know everything. Each derived fact is marked `definite` (always true) or `possible` (might be true). The tools never present a "possible" as a "definite" (§5).
5. **Static and runtime facts are separate.** Static facts come from reading the source. Runtime facts come from `ley test` playthroughs (§6) and only exist when a run report is supplied.
6. **Versioned.** The model has a version number. Rules and tools state which version they need.

## 2. Items

Each item has a `kind`, an `id` (such as `scene:tavern_arrival`), a `name`, a `file`, a `line` and the fields below.

### 2.1 Project

| Field | Meaning |
|---|---|
| `name`, `seed` | From `ley.toml`. |
| `files` | All `.ley` files. |
| `tick_name`, `units` | The time words from `ley.toml` (SPEC §6.1). |
| `strictness` | `relaxed`, `standard` or `strict`. |
| `allow_force` | Whether `force next` is allowed. |

### 2.2 File

`path`, `line_count`, `items` (everything declared in it).

### 2.3 Scene

| Field | Meaning |
|---|---|
| `name`, `file`, `line` | Where it is. |
| `parameters` | Name and type of each. |
| `when` | The condition, or none. |
| `entry` | `automatic` (has `when`) or `call_only` (no `when`). |
| `priority` | A whole number, 0 if unset. |
| `once` | Whether it can play only one time. |
| `takes` | Ticks it costs; 1 if unset. |
| `sequence` | The sequence it belongs to, if any. |
| `line_count` | Lines in the scene, including blanks inside it. |
| `ends` | The ways it can finish: any of `hub`, `continue`, `return`, `finish_game`, `falls_off` (reaches the end of the text with nothing). |
| `calls`, `forces`, `fires` | Scenes called, scenes forced, events fired. |
| `reads`, `writes` | Variables and fields it reads or sets, including values used inside text `{ }`. |
| `hubs` | Its hubs. |
| `endings` | Ending names from `finish_game "..."`. |

### 2.4 Hub and option

A **hub** has `scene`, `line`, `options`. An **option** has `text`, `guard` (its `if`), `takes`, `calls`, `writes`, `exits` (whether it contains `return` or changes the place), and `line`.

### 2.5 Variable

| Field | Meaning |
|---|---|
| `name`, `file`, `line` | Where declared. |
| `type` | The type, and `type_source`: `declared` or `inferred`. For collections also `collection` (`list`, `set`, `map`, `stack`, `queue`, `deque`, `pqueue`, `counter`, `grid`, or `none`) and `element_type`. |
| `range` | For `int[a..b]` and `double[a..b]`. |
| `initial` | Starting value. |
| `readers`, `writers` | Scenes, rules, functions and options that read or set it. |
| `changed_by_rules` | Whether any rule sets it. |

Entity fields are also variables, named `Npc.trust`. See §4 for how reads and writes are attributed.

### 2.6 Entity type, instance, trait

- **Entity type:** `name`, `parent` (from `is`), `traits` (from `has`), `fields`, `functions`, `rules` (including those inherited from traits), `instances`.
- **Instance:** `name` (such as `barkeep`), `type`, `initial` values.
- **Trait:** `name`, `fields`, `requires`, `rules`, `users` (the entity types that have it).

### 2.7 Rule

| Field | Meaning |
|---|---|
| `name`, `scope` | `global`, or `entity:Npc`, or `trait:Hungry`. |
| `triggers` | Each is `every N unit` or `on event name`. |
| `for_each` | The entity type it loops over, if any. |
| `priority` | Whole number, 0 if unset. |
| `reads`, `writes`, `fires` | As for scenes. |
| `handles` | Events it reacts to. |

### 2.8 Relation

`name`, `type`, `between` (the two entity types), `symmetric`, `initial`, `readers`, `writers`. Access such as `trust[barkeep, guard]` is recorded against the relation `trust`; when both names are literal instances the pair is recorded too, otherwise it counts as "any pair".

### 2.9 Event, function, enum

- **Event:** `name`, `params` (typed or untyped), `fired_by`, `handled_by`.
- **Function:** `name`, `params`, `returns`, `callers`, `calls`, `reads`, `writes`.
- **Enum:** `name`, `values`.

## 3. Relations

Relations are the edges of the model. All are derived from source.

| Relation | From | To | Meaning |
|---|---|---|---|
| `calls` | scene, option, function | scene, function | A `call` or function call. |
| `forces` | scene | scene | `force next`. |
| `fires` | scene, rule | event | `fire`. |
| `handles` | rule | event | `on event`. |
| `reads` / `writes` | scene, option, rule, function | variable | See §4. |
| `contains` | file, sequence, scene | scene, hub, option | Structure. |
| `is` / `has` | entity | entity / trait | Inheritance and traits. |
| `unlocks` | scene or rule | scene or rule | **Derived.** See §5.1. |

## 4. Reads and writes

The model tracks which variables each item reads and writes, because the scene graph, "unlock" edges and many lint rules depend on it.

- **Reads** include `when` conditions, `if` conditions, option guards, values used in text `{ }`, arguments, and the right-hand side of assignments.
- **Writes** include `=`, `+=` and friends, and anything a called function writes.
- **Precision.** `barkeep.trust += 5` is recorded against the **instance** field `barkeep.trust`. `person.trust -= 2` inside `for each person in Npc` cannot name one instance, so it is recorded against the **type** field `Npc.trust`, meaning "any Npc". A rule reading or writing `Npc.trust` is treated as touching every instance.
- Writes through a function call are followed into the function. Recursion is followed once and marked `possible`.

## 5. Derived facts

All derived facts carry a certainty, `definite` or `possible`.

### 5.1 Unlock edges

If item A writes variable `v`, and item B reads `v` in its `when` (or in a rule's condition), the model adds `A unlocks B` through `v`. The certainty is `definite` when B's `when` is a plain comparison on `v` that A's written value satisfies, and `possible` otherwise. This is the dotted line on the scene graph.

### 5.2 Reachability

| Fact | Meaning |
|---|---|
| `reachable` | `definite` if some chain of calls and unlocks from the starting state makes the scene's `when` true; `possible` if conditions are too complex to settle; `unreachable` (always `definite`) if the `when` can never be true, such as one that needs a variable nothing ever sets to that value. |
| `dead_end` | A moment where the director finds no eligible scene and no hub is active. |
| `call_only_unused` | A `call_only` scene that nothing calls. |
| `ends_open` | A scene whose `ends` includes `falls_off`. This is the "no hub or continue" prompt. |
| `hub_no_exit` | A hub with no option that returns or changes the place. |

### 5.3 Simulation facts

| Fact | Meaning |
|---|---|
| `never_changed` | A variable no scene, rule or function ever writes after its declaration. |
| `never_read` | A variable that is written but never read. |
| `contested` | Two rules of the **same priority** write the same field. |
| `range_risk` | A write that could leave a variable's declared range (`possible`; for example `trust -= 2` every tick against `int[0..100]`). |
| `rule_never_fires` | A rule whose trigger cannot occur, such as `on event` for an event nothing fires. |
| `scripted_overlap` | A scene that scripts an NPC while a rule keeps changing that NPC. |
| `time_stuck` | A path where `takes 0` scenes can loop and time never advances. |
| `recursion` | A call cycle with no exit. |

### 5.4 Pattern groups (for suggestions)

The "implicit structure" suggestions (SPEC §9.4) read these:

| Group | Meaning |
|---|---|
| `prefix_group` | Variables sharing a name prefix (`has_sword`, `has_torch`, `has_rope`). Fields: `prefix`, `members`, `count`, `type`, `all_bool`. |
| `numbered_group` | Variables differing only by a number (`guard1_hp`, `guard2_hp`). Fields: `stem`, `members`, `count`, `type`. |
| `if_chain` | A chain of `if`/`else if` on one variable. Fields: `variable`, `count`, `scene`. |
| `near_duplicate_scenes` | Scenes whose text and structure differ by only a few words. Fields: `scenes`, `differences`. |

## 6. Runtime facts (from `ley test`)

`ley test` writes a **run report** (JSON). A linter run can load it with `ley check --with-report FILE`. Without a report, runtime fields do not exist, and a rule that needs them is skipped with a note.

| Item | Runtime fields |
|---|---|
| Scene | `reached_count`, `reached_ratio`, `first_tick` (min, median, max) |
| Ending | `reached_count`, `reached_ratio`, `first_tick` |
| Variable | `min_seen`, `max_seen`, `mean_seen`, `out_of_range_count` |
| Rule | `fired_count` |
| Run | `seed`, `ticks`, `ended_with`, `stuck` (true if no scene could play) |

Runtime codes use the same families as static ones (`F011`: a scene reached by 0 of N runs).

## 7. Graph output

`ley graph` writes plain JSON, independent of any editor.

```json
{
  "model_version": 1,
  "nodes": [
    {"id": "scene:tavern_arrival", "kind": "scene", "name": "tavern_arrival",
     "file": "tavern.ley", "line": 3, "group": "tavern.ley",
     "flags": {"once": true, "entry": "automatic", "reachable": "definite"}},
    {"id": "rule:hunger_grows", "kind": "rule", "name": "hunger_grows",
     "file": "world.ley", "line": 21, "group": "world.ley", "flags": {}}
  ],
  "edges": [
    {"from": "scene:tavern_arrival", "to": "scene:ask_about_merchant",
     "kind": "call", "certainty": "definite"},
    {"from": "scene:ask_about_merchant", "to": "scene:north_road_hint",
     "kind": "unlock", "via": "knows_north_road", "certainty": "definite"},
    {"from": "rule:hunger_grows", "to": "rule:grumpy_when_hungry",
     "kind": "unlock", "via": "Npc.hunger", "certainty": "definite"}
  ],
  "warnings": [
    {"code": "F007", "severity": "warning", "node": "scene:old_shed",
     "file": "shed.ley", "line": 2,
     "message": "This scene ends with no hub, continue or return.",
     "fixes": [{"title": "Add `continue`", "level": "safe"}]}
  ]
}
```

- **Node kinds:** `scene`, `hub`, `rule`, `entity`, `trait`, `event`, `function`, `variable`, `ending`.
- **Edge kinds:** `call`, `unlock`, `force`, `fire`, `handles`, `reads`, `writes`.
- **Views** (Story, Sim, Variable) are filters over this one file: the viewer chooses which kinds to show. The compiler does not write three graphs.
- When a run report is supplied, nodes gain a `runtime` object with the fields in §6.

## 8. Query vocabulary for custom rules

The `for each` line of a custom rule (GRAMMAR §10) names things from this closed list. Anything else is an error with a "did you mean" suggestion.

| Phrase | Items | Fields available |
|---|---|---|
| `scene` | every scene | the scene fields in §2.3 |
| `scene in sequence` | scenes inside a sequence | the same, plus `sequence` |
| `hub` | every hub | `scene`, `options`, `option_count`, `line` |
| `option` | every hub option | the option fields in §2.4 |
| `rule` | every rule | the rule fields in §2.7 |
| `entity` | every entity type | `name`, `parent`, `traits`, `fields`, `instances`, `depth` (levels of `is`) |
| `instance` | every instance | `name`, `type`, `initial` |
| `trait` | every trait | `name`, `fields`, `users` |
| `variable` | every variable and field | the variable fields in §2.5 |
| `record` | every record | `name`, `fields`, `users` |
| `relation` | every relation | the relation fields in §2.8 |
| `event` | every event | the event fields in §2.9 |
| `function` | every function | the function fields in §2.9 |
| `ending` | every ending name | `name`, `scenes` |
| `file` | every file | `path`, `line_count` |
| `group of variables sharing a prefix` | `prefix_group` | §5.4 |
| `group of numbered variables` | `numbered_group` | §5.4 |
| `chain of if branches` | `if_chain` | §5.4 |
| `group of near-duplicate scenes` | `near_duplicate_scenes` | §5.4 |

A `where` clause may use any listed field with the ordinary expression syntax, plus the derived facts as yes/no fields (for example `scene.unreachable`, `variable.never_read`, `rule.contested`). Fields from the run report are only available when a report is loaded.

The two sample rules from the spec, written against this vocabulary:

```
lint Y010 "Scene is too long"
  severity warning
  for each scene where scene.line_count > 80
    report "{scene.name} has {scene.line_count} lines"
    suggest "Split it into smaller scenes"

lint N010 "Flags that look like a list"
  severity hint
  for each group of variables sharing a prefix where group.all_bool and group.count >= 3
    report "{group.count} flags start with `{group.prefix}`"
    fix convert_to_list(group)
```

## 9. Fixes

A custom rule's `fix` names one of these actions. All of them are **declarative edits**, shown as a diff before they apply, and each is one undo step.

| Action | What it does | Level |
|---|---|---|
| `rename(item, new_name)` | Renames everywhere, across all files. | safe |
| `replace_text(item, old, new)` | Replaces text in the item's lines. | safe |
| `insert_line(item, where, text)` | Adds a line. | safe |
| `delete_line(item, line)` | Removes a line. | safe |
| `add_clause(scene, clause)` | Adds `once`, `takes`, `priority` and so on. | safe |
| `convert_to_list(group)` | Turns a group of flags into one list. | unsafe, writes a save migration |
| `convert_to_map(group)` | Turns a group into a map. | unsafe, writes a save migration |
| `extract_scene(scene, from, to)` | Moves lines into a new scene and calls it. | unsafe |
| `add_type(variable, type)` | Adds a type annotation. | safe |

Unsafe fixes ask for confirmation. Where a fix changes the shape of saved data, it also writes a **save migration** so existing saves still load (SPEC §9.2).

## 10. Versioning and stability

- The model carries `model_version` (an integer). A rule file may say `requires model 1`.
- Adding a field or an item kind does not change the version. Removing or renaming one does.
- Within one version, field names, id formats and the vocabulary in §8 do not change.

## 11. Settled and open

**Settled on 2026-12-19**

1. **Depth of "possible" analysis:** start shallow. Plain comparisons and enums are followed; anything more complex is marked `possible`. It can be deepened later without changing the model.
2. **Near-duplicate scene detection (§5.4):** not in version 1.
3. **Run reports** keep one sample playthrough per ending, for the time scrubber.
4. **Other languages:** the model is exposed as JSON files first; a library comes later.
5. **Library code** (from `import`) is tagged `library` and skipped by lint rules by default.
6. The simulation checks in §5.3 and the rule vocabulary in §8 are approved as a **starting set**, to be extended.
7. Questions about a thing's relations go through the built-in `related(...)` and ordinary loops, not special syntax.

**Open**

1. Whether the model should flag unbounded growth: a collection that is added to by a rule every tick and never emptied (a possible `S` code, `collection_grows`).
