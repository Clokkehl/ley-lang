# Ley, for programmers and advanced authors

This is the long README. If you are new, start with [README.md](README.md) and [GUIDE.md](GUIDE.md) instead. How scenes are chosen, in full detail: [SCENE-ORDER.md](SCENE-ORDER.md).

Useful pages: [SPEC.md](SPEC.md) (every rule and decision), [GRAMMAR.md](GRAMMAR.md), [STDLIB.md](STDLIB.md), [PROGRAM-MODEL.md](PROGRAM-MODEL.md), [AGENTS.md](AGENTS.md) (rules for people and agents changing the code).

A free, open-source language for writing interactive stories where **the world runs by rules**.

Pronounced "lay" (rhymes with *day*). Spanish *ley* means law or rule; ley lines are the hidden lines connecting places. Files end in `.ley`.

> **Where this stands:** a Python prototype and a Rust core both play games today, and agree with each other on every test. A web player and a packaged installer are not built yet.

## What it's for

You describe your world: people with moods, hunger, loyalties. You describe the rules for how those change over time. Then you write the scenes that play out when the world reaches the right moment. You don't have to hand-write every possible NPC sequence.

You can also ignore all of that and write a plain branching story. Both work, and you can mix them.

## How it plays

Here is what a player sees in a small tavern game (an early example). Nothing in the story text changes between these two visits. The world did it.

**Day 1**

> Rain drips from your coat as you step inside.
> Maren looks up. She gives a short nod.
> 1. Ask about the missing merchant
> 2. Buy a drink
> 3. Leave

**Day 9** (Maren has gone hungry for a week)

> Rain drips from your coat as you step inside.
> Maren looks up. She looks tired and irritable.
> 1. Ask about the missing merchant
> 2. Buy a drink
> 3. Leave

She is also less willing to talk, because a rule lowered her trust each day she was hungry.

## A taste

```
entity Npc                            # a kind of person
  hunger = 0
  trust = 50

Npc barkeep                           # one specific person
  trust = 40

rule hunger_grows                     # the world changes by itself
  every day, for each person in Npc
    person.hunger += 1
```

The full example, with scenes, is in [tests/showcase/tideglass](tests/showcase/tideglass).

## Start here (planned, not available yet)

Your first story will be one file:

```
scene start
  "You wake in a quiet room."
  hub
    "Open the door"
      "It opens onto a long corridor."
    "Go back to sleep"
      "The dream returns."
```

and one command to play it:

```
ley run
```

## Plain-words glossary

| Word | Means |
|------|-------|
| **scene** | A moment in your story. It says when it can happen, then what happens. |
| **hub** | A menu the player returns to, such as "Ask / Buy / Leave". A hub can be as small as one "Continue" button. |
| **call** | Go and play another scene, then come back to where you were. |
| **return** | This scene is done; go back to whoever called it. |
| **continue** | This scene is done; let the game decide what happens next. |
| **priority** | When several scenes could happen, the highest number goes first. |
| **once** | Put it in a scene to make it play only one time. |
| **finish_game** | Ends the game. You can name the ending: `finish_game "The Long Road"`. |
| **int, double, bool, text** | The four kinds of value: whole number, number with a decimal part, true/false, words. You never have to write them down; Ley works them out. |
| **entity** | A kind of thing in the world, such as a person, with its own facts (hunger, trust). |
| **rule** | A change the world makes by itself, such as "every day, hunger goes up." |
| **tick** | One step of time. You choose what to call it (day, turn, cycle) in `ley.toml`. |
| **seed** | A starting number for the game's dice. The same seed gives the same game, which helps with testing. |
| **trait** | A reusable bundle of facts and rules, such as "Hungry", that any person or creature can have. *Advanced.* |

## Why another language

- Existing choice-game languages make authors hand-write every NPC sequence.
- Selling a game made with some of them needs a licence or a royalty share.
- Their tools for finding mistakes are thin.

Ley is:

- **Rules first.** Define how the world behaves and let it run. Or hand-write scenes. Or both.
- **No spaghetti.** No `goto`. One clear game loop. Scenes say when they can happen.
- **Friendly.** Plain-language errors with fixes you can undo.
- **Free.** Apache 2.0. Games you make are entirely yours.

## Try the prototype

A small Python prototype can already play Ley games, run hundreds of random playthroughs and draw the scene graph. It needs only Python 3.11 or newer:

```
python3 proto/ley.py run  tests/showcase/tideglass
python3 proto/ley.py test tests/showcase/tideglass --runs 300
```

[`examples/reference`](examples/reference) has three simple examples and a complex one for every feature. `tests/showcase/tideglass` is a lighthouse game that uses every element of the language. See [PROTOTYPE-NOTES.md](PROTOTYPE-NOTES.md) for what it does and what it found.

## For developers

Rust core, bytecode virtual machine, WebAssembly runtime. A linter and type checker (`ley check`), a formatter (`ley format`), a parallel playtester (`ley test`) and a scene-graph generator (`ley graph`) are planned. See [SPEC.md](SPEC.md) §9 onward, [GRAMMAR.md](GRAMMAR.md) for the formal grammar, and [PROGRAM-MODEL.md](PROGRAM-MODEL.md) for what the tools know about a game, and [STDLIB.md](STDLIB.md) for the built-in data structures.

## Contributing

Not open yet. Read the spec and open an issue with questions or objections. "I didn't understand this" counts as a useful issue.

## Licence

Apache 2.0. See [LICENSE](LICENSE).


## Finding and renaming variables

`ley symbols PROJECT` lists every global variable (type, start value, reads, changes, where it is declared, and warnings such as "never used").
`ley rename PROJECT OLD NEW --dry-run` shows a project-wide rename; without `--dry-run` it makes it. It refuses when the name is also a field, scene or `let`, because it could not tell which you mean. In VS Code, press F2 on a variable, or use the Variables tab of the Ley panel.

## Saving, going back and checkpoints

At any choice you can type `save castle`, `load castle`, `saves`, `back` (undo the last choice), `checkpoints` and `back NAME`. Authors mark safe points with `checkpoint("name")`, and can switch `back` off with `allow_back = false` under `[project]`. Saves are kept in `.ley-saves/` and survive edits to the story: options are matched by their text, and `[renamed]` in `ley.toml` maps old text to new text. Whatever a player types is treated as plain text only, never as code.

## Tables instead of code (`ley build-rules`)

Put spreadsheets in a `setup/` folder: `Item.csv` (a header row `id,price,label`, then one row per thing) makes a kind of thing called `Item`; `rules.csv` (`name,when,do`, such as `hunger_grows,every day,hunger += 1`) makes rules; `config.toml` gives defaults for `ley.toml`. They are read every time the game loads, so there is nothing to rebuild. `ley build-rules PROJECT` writes the Ley they turn into to `generated/rules.ley` so you can read it. Cells are plain data: braces and quotes in a label show as typed.


## Scene triggers in one line

`scene s once`, `scene s always`, `scene s when COND [once]`. See [SCENE-ORDER.md](SCENE-ORDER.md).

## Typos and project problems (`ley lint`)

`ley lint PROJECT [--json]` reports names defined nowhere (with "did you mean"), calls to scenes or events that do not exist, setup-table errors, and the scene-graph warnings. The VS Code extension runs it on open and save.
