# Showcase game

`last-ferry/` is a small multi-file game (`world.ley`, `story.ley`, `libs/harbour.ley`, `ley.toml`) that uses every
feature of the language at least once: scenes, hubs with hints and `takes`, `call`/`return`/`continue`, `first_time`,
a `sequence`, typed variables and ranges, text variants and conditions, loops with `skip`/`stop`, functions, every
collection (list, set, map, tuple, stack, deque, pqueue, counter, grid), records, enums, entities and traits,
rules (every, `chance`, `cooldown`, `whenever`, `on event`), events (`fire ... after`, `... at day N`), relations,
time units, random curves, percentages, modifiers, `lasting`/`until`, `gains`/`loses`, queries, `unless`, `if ... else`
values, text helpers, pronouns, tags, skill checks, history (`.times`, `.last`, `.since`), `todo`, and `import`.

It is tested three ways: its transcript is a golden file (`tests/golden/`), Python and Rust must play it identically
(`rustrun`), and the `showcase` suite plays it 300 times and fails if any playthrough errors, any scene is never
reached, or any warning other than the intentional `todo` appears.
