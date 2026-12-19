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

### The random generator must be decided first (SPEC row 65)

The prototype uses Python's Mersenne Twister, seeded from text, with the C library's `log` and `cos`. Rust cannot match that bit for
bit. Pick one algorithm (for example PCG64 seeded from a SHA-256 of the stream name, with a fixed `ln`/`cos` implementation), write it
into SPEC, port it to the Python prototype too, and regenerate the golden transcripts once, on purpose. After that the two must agree
exactly, which is also what makes saves and replays portable across machines.

## Stage 4: WASM and the CLI

`ley` as one binary (`run`, `test`, `graph`, `format`, `fix`), then a WASM build so a game runs in a browser.
