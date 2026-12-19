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
