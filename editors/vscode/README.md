# Ley for VS Code

Syntax highlighting, bracket and indent handling, and live error squiggles for `.ley` files. No build step and no npm
packages: the extension is plain JavaScript.

## Install (development)

Copy or link this folder into your VS Code extensions folder, then restart VS Code:

```
ln -s "$PWD/editors/vscode" ~/.vscode/extensions/clokkehl.ley-lang-0.0.1      # macOS / Linux
```

Or press F5 in this folder inside VS Code to launch an Extension Development Host. To make a `.vsix` to share:
`npx @vscode/vsce package` in this folder.

## Errors

Open the Ley repository (or a project inside it) as the workspace folder. The extension runs the Rust checker
`core/target/release/ley-check` if you have built it (`cargo build --release --manifest-path core/Cargo.toml`), otherwise
`python3 tools/check_grammar.py`. Both give the same answers. Set `ley.checker` to point somewhere else.

What it shows today: every syntax error, with the same friendly message the command line gives. What it does not show yet:
errors that need the whole project (a name that clashes, a scene that is never reached, the `ley graph` lints). Those come when
the Rust core can load a whole project; the extension will then switch to a proper language server (hover, go to definition,
rename, format with `ley format`, quick-fix with `ley fix`).

## Control panel and branch map

Run **Ley: Open control panel** (or click `Ley` in the status bar). It has a button for every `ley` command:
check, run (with a seed), play in a terminal, test (N playthroughs), find a goal, format, fix, and the check-only
versions of format and fix. Output shows in the panel.

**Branch map** (button, or **Ley: Show branch map**) draws your scenes and rules as boxes with arrows, like Twine's
story map. It comes from `ley graph`.

- Blue arrows are `call`, red are `force next`, purple are `fire`, green are `unlock` (hover for the variable).
  Dashed arrows are "possible" (inside an `if`). Tick the boxes top left to hide a kind.
- Green boxes end the game, grey ones are call-only scenes, purple hexagons are rules, dashed borders are triggered scenes.
- Drag boxes to move them (positions are remembered), scroll to zoom, drag the background to pan, click a box to open that scene.
- Warnings from the checker are listed bottom right; click one to jump to its line.

Settings: `ley.cli` (command to run, default `python3 -I proto/ley.py`) and `ley.project` (default: the project of the open file).
Not yet tested inside a real VS Code window, only syntax-checked and smoke-tested with a stand-in page.

## Colours

The rainbow colours are on by default for `.ley` files, in whatever theme you use (a bright set for dark themes, a deeper set for light themes).
They only touch Ley's own scopes, never other languages. To turn them off, override `editor.tokenColorCustomizations` in your settings.
For the full look including the background, pick **Ley Rainbow (dark)** or **Ley Rainbow (light)** under "Preferences: Color Theme".

## Typos and project problems

As well as the live grammar check, every time you open or save a `.ley` file (or a table in `setup/`) the extension runs `ley lint` on the whole project and underlines:

- names that are not defined anywhere (`golld += 1` when you meant `gold`), with a "did you mean" hint, in red;
- a `call`, `force` or `fire` of a scene or event that does not exist, in red;
- mistakes in `setup/` tables, on the file and row, in red;
- the scene-graph warnings (a scene that can never play, and so on), in yellow.

A name counts as defined if it is a global, a constant, a thing, a scene, a function, a built-in, the clock, a field, or is bound anywhere by `let`, `for each`, a parameter or a comprehension. That is generous on purpose, so a red name is a typo rather than a scoping opinion. It reads saved files, so save to refresh. Run "Ley: Find typos and problems in this project" to check on demand.
