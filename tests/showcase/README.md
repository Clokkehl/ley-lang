# Showcase game

`tideglass/` is "The Keeper of Tideglass": a lighthouse game spread over several files that uses every element of
the language at least once. Each file and each major section starts with a comment block that says what is being
shown, why, and what the nearest ChoiceScript equivalent is (and says plainly when ChoiceScript cannot do it).

```
tideglass/
  ley.toml                 project, clock (day, week), dice model, limits, achievements
  world/setup.ley          imports, enums, records, traits, entities, instances, relations, events, every variable and collection
  world/rules.ley          functions, rules, modifiers, grammars
  story/prologue.ley       sequence, ask, choose_pronouns, hubs with every option keyword
  story/lighthouse.ley     the daily hub, NPC goals, chat/relations, every collection method
  story/almanac.ley        maths, text and random functions, match
  story/village.ley        market, dice, checks, lasting/until, knows/tell, force next
  story/storm.ley          events, whenever scenes, history, the storm night and the endings
  libs/harbour.ley         library (imports another library, has an entity, a scene and functions)
  libs/charts/tide.ley     library in a sub-folder, used with a dotted import
```

Run it with `python3 -I proto/ley.py run tests/showcase/tideglass --seed 1`. It is clean under `ley format --check`
and `ley fix --check`, and has one intentional `todo` (N001).

## Coverage checklist

Structure: `import` (alias, dotted, library importing a library), `enum`, `record`, `trait` (`requires` field and
`fn`, fields, `fn`, `every`), `entity` (`is`, `has`, fields with types and ranges, `fn`, `every`), instances,
`relation` (one-way, `symmetric`), `event` (typed, untyped), `fn` (typed, untyped, recursion, `let`), `scene`
(parameters), `sequence`, `rule`, `modifier`, `grammar`.

Scene clauses: `when`, `priority`, `once`, `whenever`, `on event`,
`unless`, `cooldown`, `chance`, several `tag`s, `takes`.

Rules and modifiers: `every day / week / 3 days / tick`, `for each`, `on event(args)`, `whenever` (with `for each`),
`chance`, `cooldown`, `priority`; modifiers with `=  +=  -=  *=  /=` and `-= 30%`.

Statements: narration, `=  +=  -=  *=  /=`, unpacking, `lasting`, `until`, `call`, `fire` (plain, `after`, `at day`),
`after` block, `return`, `continue`, `finish_game`, `force next`, `takes`, `if / else if / else`, `unless / else`,
`for each` (one name, two names, `where`), `repeat N times`, `while`, `stop`, `skip`, `gain`, `lose`, `gains`
(number, collection, trait), `loses`, `todo`, `match` (ranges, comma lists, `else`), `hub`, `first_time / else`, `let`.

Hub options: `if`, `unless`, `needs`, `once`, `hint`, `takes`.

Expressions: `a if c else b`, `??`, `and / or / not`, comparisons, `in`, `not in`, ranges, `% of`, percentage values
(`let tithe = 5%`), slices, list / tuple / set / map literals, comprehensions, queries (`count any all none max min sum
average median sorted` with `where` and `by`).

Types and collections: `int` and `double` with ranges, `bool`, `text`, entity types, list, tuple, set, map, stack,
queue, deque, pqueue, counter, grid, record; every method of each.

Text: `{expr}`, `{if ..|else if ..|..}`, `{a|b}`, `cycle:`, `stick:`, escapes, nested quotes, `grammar` with weights
and nested rules.

Built-ins: `ask choose_pronouns who_knows tell act best_action scores achieve achieved achievements tick elapsed
every_nth count any all none average median sorted rand bell normal poisson exponential triangle rand_low rand_high
plural article the join_and join_or words ordinal check check_chance scenes roll random_int chance weighted_pick
length min max clamp round abs floor ceil sum sqrt pow upper lower capitalize trim replace starts_with ends_with
split join text int double related assert type_of set stack queue deque pqueue counter grid`; pronoun helpers
(`they them their theirs themself are were have does s`, capitalised, custom `/plural` sets); history (`.times .last
.since .tags`); knows; NPC goals; achievements.

## How it is tested

Its transcript is a golden file (`tests/golden/`), Python and Rust must play it identically (`rustrun`), and the
`showcase` suite plays it 300 times and fails if any playthrough errors, any scene is never reached, or any warning
other than the intentional `todo` appears.
