# Which scene plays next? Every rule, in order

This page explains exactly how Ley decides what happens next. Nothing here is random unless it says so, and even the random parts are fixed by the game's **seed**: the same seed and the same choices always give the same game, in Python and in Rust.

## The short version

1. Time moves forward. Rules run.
2. Scenes started by `whenever` or `on event` play first, best `priority` first.
3. Then the game picks **one** ordinary scene: it keeps the scenes whose `when` is true, drops the ones that are used up or cooling down, takes the highest `priority` group, rolls any `chance`, and picks one of what is left with its own seeded dice.
4. If nothing can play, the game stops with "stuck".

## 1. How a scene gets a trigger

A scene needs **one way to start**. These are the ways, and they are the only ways:

| You write | The scene starts when | How it is picked |
|---|---|---|
| `when CONDITION` | the condition is true at the moment the game chooses | by the director (section 3) |
| `always` | every time the game chooses | by the director. Same as `when true` |
| `once` on its own (no `when`, `whenever`, `on event`) | as soon as the game chooses, one time | by the director. Same as `when true` plus `once` |
| `whenever CONDITION` | the condition **turns** from false to true | straight away, before the director (section 4) |
| `on event NAME` | that event is fired | straight away, before the director (section 4) |
| `call NAME` / `force next NAME` | another scene says so | right then / as the very next scene (section 6) |
| inside a `sequence` | all earlier scenes in the sequence have played | by the director, in order (section 7) |

You can write these on the scene line (`scene dusk when lamps >= 2 once`) or on lines under it. The two forms mean exactly the same.

A scene with **no way to start and nobody calling it** can never play. The checker warns about it (F001, "can never play").

### Mixing triggers

| Mix | Result |
|---|---|
| `when` + `once` | fine: picked when true, only one time |
| `when` + `unless` | `unless X` means `and not X`. Both must hold |
| `when` + `whenever` / `on event` | **error**: a scene is picked by `when` or started by a trigger, not both |
| `always` + any other trigger | **error**: pick one |
| `always` + `once` | fine: eligible every time until it has played once |
| `once` + `whenever` / `on event` | fine: the trigger fires it, `once` stops a second time |
| `chance`, `cooldown`, `priority`, `tag`, `takes` | add to any of the above, see below |

**Watch out:** a scene that is only ever **called**, and has a bare `once`, can now also play by itself, because bare `once` means "eligible now". Give a called-only scene no `once` at all, or give it a parameter (scenes with parameters are never picked by the director).

## 2. The loop, step by step

Each turn of the game does these things in this order. Nothing is reordered by file names or by the order you wrote scenes.

1. **Time moves.** Only after the first scene: the clock goes forward by the cost of the scene that just played (default 1 tick, or what `takes` says). For each tick, in order: rules (`every`) run, then delayed events that are due (`fire ... after`), then the game **settles** (section 5).
2. **Triggered scenes drain.** Scenes waiting from `whenever` or `on event` play now (section 4).
3. **The director picks one scene** (section 3) and plays it.
4. **Triggered scenes drain again.**
5. Back to step 1. The game ends when something says `finish_game`, when nothing can play ("stuck"), or when the safety limit is hit (`scenes` under `[limits]`).

## 3. The director: how one scene is chosen

Taken in this exact order:

1. **Forced scene.** If a previous scene said `force next NAME`, that scene plays. Everything below is skipped, once.
2. **Make the candidate list.** A scene is a candidate when:
   - it has a `when` (or `always` / bare `once`, which are `when true`), and that `when` is true now;
   - it has **no parameters** (scenes with parameters are called, never picked);
   - it is not `once` with a past play (any earlier play counts, even through `call`);
   - it is not cooling down (`cooldown 3 days` means 3 days since it last started).
3. **Group by `priority`** (default 0, any whole number, negative is fine). Start with the highest.
4. **Roll `chance` inside that group only.** A scene with `chance 30%` rolls its own dice, seeded by the game seed and the scene's name. Scenes without `chance` always pass. If at least one passes, the choice is made from the ones that passed. If **none** pass, the next lower priority group is tried. A scene's roll does not change when you add or remove other scenes.
5. **Several left? Sort by name, then draw.** The survivors are put in alphabetical order, so file names and the order you wrote them never matter. If there is more than one, the game's `director` dice picks one. The `director` dice is a separate seeded stream: same seed, same history, same pick.
6. **Nothing left?** The game is stuck and ends.

So: **priority beats everything; chance can knock a scene out of its group; ties are decided by the seeded `director` dice, not by order.** If you want one scene always before another, give them different priorities, or use a `sequence`.

## 4. Scenes started by `whenever` and `on event`

These do not go through the director.

- `whenever COND` fires on the **edge**: the moment the condition changes from false to true. It does not fire again while it stays true. It fires again if it goes false and then true.
- `on event NAME` fires when `fire NAME` happens.
- Either one puts the scene in a waiting line. The line is played in order of **priority (highest first), then the order they were added**.
- `once` and `cooldown` are checked when the scene is about to play.
- `chance` is **not** used for triggered scenes. (Use `if chance(30%)` inside the scene.)
- A triggered scene costs **0 ticks** unless it says `takes`. It does not move the clock.
- The line is emptied before and after every director pick.

## 5. Settling

After rules run, after every scene, and after events, the game "settles" like Magic's state-based actions:

1. `until` effects that have ended are removed.
2. Every `whenever` is checked. The ones that just turned true are collected, sorted by priority then by the order they appear in the files.
3. Rule triggers run. Scene triggers join the waiting line.
4. Events fired meanwhile are processed.
5. Repeat until nothing new fires. If it keeps going for `settle_rounds` rounds (default 100) the game stops with an error, because something is firing itself in a loop.

## 6. `call` and `force next`

- `call NAME` plays that scene now, inside the current scene, and comes back at `return` or when it ends. It ignores `when`, `priority` and `chance`. It does count as a play, so `once` is used up, and it is not an ordinary pick, so it costs 0 ticks unless it says `takes`.
- `force next NAME` makes the **next director pick** be that scene, ignoring `when`. It is cleared as soon as it is used.
- `continue` ends the scene and lets the director pick. `finish_game` ends everything.

## 7. `sequence`

A `sequence` is a list of scenes that play in the order written, one each.

- A member is a candidate only when all earlier members have played.
- A member plays at most once.
- A member may have a `when`; until it is true the sequence waits there, and the later members wait too.
- A member without `when` is eligible as soon as it is its turn.
- Members compete with ordinary scenes in the same director pick, under the same priority, `chance` and tie rules.
- A bare `once` inside a sequence adds nothing (the sequence already means once). It does **not** become `when true`.

## 8. Time costs

- A scene picked by the director costs **1 tick** unless it says `takes N unit`. `takes 0 ticks` is free.
- A scene started by `call` or a trigger costs **0** unless it says `takes`.
- The cost is paid before the next scene is picked, one tick at a time, so rules and delayed events run in between.

## 9. What is NOT affected by order

These never change a result:

- file names or the order of files in a folder (files load in alphabetical order, and the director sorts by name)
- the order you wrote scenes inside a file (only the order of `whenever` checks inside one settle round uses it, and that is the same every run)
- adding or removing another scene's `chance` (each `chance` has its own dice)
- Python vs Rust (every rule here is tested to give the same game in both)

## 10. Cheat sheet

| Question | Answer |
|---|---|
| Two scenes, same priority, both true? | Seeded `director` dice, after sorting by name |
| Higher priority has `chance 20%` and fails? | The next priority group is tried |
| `once` scene was run by `call`? | It counts as played; the director will not pick it |
| `whenever` is true at the start? | No firing: the game notes the starting state first |
| `whenever` stays true? | Fires only once, until it goes false then true |
| Scene has parameters? | Never picked, only called |
| Scene has nothing? | F001 warning, never plays |
| Nothing can play? | Game ends "stuck" |
| What if I want a fixed order? | `sequence`, or distinct priorities, or `force next` |
