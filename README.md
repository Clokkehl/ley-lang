# Ley

Ley is a free tool for writing interactive stories, the kind where the reader makes choices.

You write plain text. Ley turns it into a game.

## Your first story

1. Install **Python 3.11 or newer** (python.org). Download this folder.
2. Make a new folder called `mygame`.
3. Inside it, make a file called `story.ley` and paste this in:

```
scene start once
  "You wake in a quiet room."
  hub
    "Open the door"
      "It opens onto a long corridor."
    "Go back to sleep"
      "The dream returns."
  finish_game "The End"
```

4. Open a terminal in this folder and type:

```
python3 proto/ley.py run mygame --play
```

You will see your story and a list of choices. Type a number to pick one.

## What you just wrote

- `scene start once` is one moment in your story. `once` means it plays one time.
- The words in quotes are what the reader sees.
- `hub` is a list of choices. The lines under each choice happen when it is picked.
- `finish_game` ends the story.

That is the whole idea. You only ever need to know a few words.

## What next

- **[GUIDE.md](GUIDE.md)**: the next steps. More choices, remembering things, making the world change by itself.
- **[examples/reference](examples/reference)**: small examples for every feature. Start at the top of the list.
- **[ADVANCED.md](ADVANCED.md)**: for programmers.

## Help for editing

There is a VS Code extension in `editors/vscode` that colours your story and underlines mistakes. Mistakes also come with plain-language fixes ("did you mean `gold`?").

Ley is free and open source (Apache 2.0). Anything you make with it is yours.
