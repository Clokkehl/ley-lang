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

## Stage 2: next. Syntax tree and the real parser

Port `proto/ley_proto/parser.py` and `ast.py`: a typed tree with line numbers, the same errors (checked the same way, against the
Python parser), plus `libs/` import resolution (`proto/ley_proto/modules.py`) and `ley format` / `ley fix` (`formatter.py`).
Acceptance: the tree for every example matches the Python tree dump.

## Stage 3: the runtime

Port `interp.py`: values, the game loop (SPEC §3), rules, `whenever`, events, `after`, modifiers and temporary effects, hubs, the
standard library (STDLIB.md), text with pronouns, history, checks and goal search. Decide the bytecode VM shape here; the tree-walking
design in Python is the specification, not the design to copy.

**Acceptance tests already waiting for it:** the 93 golden transcripts in `tests/golden/`, the Turing programs in `tests/turing/`, the
error cases in `tests/error_cases.py`, the fuzz and limits suites, and the benchmark.

### The random generator: done

SPEC row 65: xoshiro256** with deterministic `ln`/`exp`/`cos`, in `proto/ley_proto/rng.py` and `core/src/rng.rs`, identical bit for bit (`tests/rng_vectors.json`, checked by `cargo test`). The golden transcripts were regenerated once for it.

## Stage 4: WASM and the CLI

`ley` as one binary (`run`, `test`, `graph`, `format`, `fix`), then a WASM build so a game runs in a browser.
