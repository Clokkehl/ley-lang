# Ley guide: the next steps

You have written a first story ([README.md](README.md)). This page covers what comes next, one small step at a time. Each part has a little example you can paste into a `.ley` file and play with `python3 proto/ley.py run mygame --play`.

## 1. Scenes

A scene is one moment. Give it a name and say when it can happen.

```
scene morning once
  "The sun comes up."
  continue
```

The ways to say when:

| Write | It happens |
|---|---|
| `once` | one time, as soon as it can |
| `always` | every time the game looks for something to do |
| `when gold > 5` | whenever that is true |
| `when gold > 5 once` | the first time that is true, and then never again |

`continue` means "this scene is finished, find what happens next". `finish_game "Name"` ends the story.

When two scenes could both happen, the one with the higher `priority` wins (`priority 5` on its own line under the scene). Same priority? The game picks one fairly, the same way every time for the same seed. The full rules are in [SCENE-ORDER.md](SCENE-ORDER.md).

## 2. Choices

Two kinds:

```
scene door once
  "A door."
  choice
    "Open it"
      "It opens."
    "Walk away"
      "You leave."
```

`choice` asks once. `hub` is the same, but it asks again after each answer, so the reader can look around before leaving. Add `if` to hide an option, and `once` to remove it after it is used:

```
  hub
    "Pick the lock" if has_pick
      "Click."
    "Ask the guard" once
      "He shrugs."
    "Leave"
      return
```

## 3. Remembering things

Give a name a value, change it later, and show it in text with braces:

```
gold = 3

scene shop once
  gold -= 1
  "You have {gold} coins."
  continue
```

Numbers, words, and true/false all work. You never have to say which one it is.

## 4. Making the world move

Time in Ley is counted in steps ("ticks"). Rules change things as time passes, with no scene needed:

```
hunger = 0

rule hunger_grows
  every day
    hunger += 1
```

For `every day` to work, make a file called `ley.toml` in your game folder with these two lines (it names what one step of time is called):

```
[time]
tick = "day"
```

Scenes can wait for the world: `scene tired when hunger > 5 once`.

## 5. Things to try

- Say what happens when the reader picks the same choice twice.
- Use `{one|two|three}` in a sentence to vary the words.
- While playing, type `back` to undo a choice, and `save castle` / `load castle` to keep your place. They are built into the player.

## 6. When something goes wrong

Ley's messages say what it expected and often what you probably meant. Two commands help:

```
python3 proto/ley.py lint mygame       # finds typos in names
python3 proto/ley.py format mygame     # tidies the spacing
```

## Words you will meet

| Word | Means |
|---|---|
| **scene** | A moment in your story. |
| **hub / choice** | A menu of choices. |
| **priority** | The higher number goes first when two scenes could happen. |
| **once** | Happens one time only. |
| **tick** | One step of game time. |
| **seed** | A starting number for the game's dice; the same seed gives the same game. |
| **entity / rule** | A kind of thing in the world (like a person), and a change the world makes by itself. |

More: [examples/reference](examples/reference) (start at the top), [ADVANCED.md](ADVANCED.md) when you want to go deeper.
