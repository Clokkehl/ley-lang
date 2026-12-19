# Ley core (Rust)

The real compiler and runtime, being built in stages next to the Python prototype. The Python prototype stays as the
reference until the Rust core passes every acceptance test below.

## Stage 1: done. Lexer and checking parser

`ley-check FILE...` accepts exactly the grammar in `GRAMMAR.md` and prints the same `ok` / `error ...: line N: message` lines as
`tools/check_grammar.py`. It is a line-for-line port, and `python3 -I tools/run_tests.py rust` proves the two agree on the verdict
**and the exact message** for every example and for tens of thousands of damaged copies (30,298 inputs agree at the time of writing).

```
cargo build --release --manifest-path core/Cargo.toml
core/target/release/ley-check examples/reference/*/*/main.ley
cargo test --release --manifest-path core/Cargo.toml
```

## Stage 2: done. Syntax tree, parser, imports

`src/ast.rs` and `src/parse.rs` port `ast.py` and `parser.py`; `src/modules.rs` ports `libs/` import resolution.

## Stage 3: done. The runtime

`src/interp.rs`, `exec.rs`, `builtins.rs`, `value.rs` port `interp.py`: the game loop (SPEC §3), rules, `whenever`, events, `after`,
modifiers, hubs, the standard library, text with pronouns. `ley run PROJECT [--seed N] [--choices 1,2,3] [--play] [--save FILE] [--load FILE]` `ley test PROJECT [--runs N]` and `ley format PROJECT [--check]` `ley graph PROJECT [--out FILE]` and `ley fix PROJECT [--check]` and `ley test PROJECT --goal ending:X` work (the whole CLI is ported). Save files are byte-identical to the Python tool's and each tool loads the other's.

**How it is checked** (`python3 -I tools/run_tests.py rustrun`, in CI):
- all 97 golden transcripts (92 examples + 5 Turing programs) match byte for byte;
- the friendly-error cases give the same message and line;
- 1,200+ randomly damaged copies of real programs give the same output, or the same error, in Python and Rust;
- `ley test` reports for all 92 examples are identical.

**Known difference:** whole numbers are 64-bit in Rust (an overflow is an error); Python's are unbounded. The suite skips only this case.

**Speed:** the 300 characters x 365 days benchmark runs in 0.04 s in Rust against 0.34 s in Python.

**Not ported yet:** nothing in the CLI. Still to do: WASM build, an editor server for VS Code, 64-bit overflow vs unbounded numbers.

### The random generator: done

SPEC row 65: xoshiro256** with deterministic `ln`/`exp`/`cos`, in `proto/ley_proto/rng.py` and `core/src/rng.rs`, identical bit for bit (`tests/rng_vectors.json`, checked by `cargo test`). The golden transcripts were regenerated once for it.

## Stage 4: WASM and the CLI

`ley` as one binary (`run` and `test` done; `graph`, `format`, `fix`, saves to go), then a WASM build so a game runs in a browser.
