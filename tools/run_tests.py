#!/usr/bin/env python3
"""Ley test runner. One command runs every robustness suite.

  python3 -I tools/run_tests.py                 run everything
  python3 -I tools/run_tests.py golden errors   run only the named suites
  python3 -I tools/run_tests.py --update        rewrite the golden transcripts (review the diff before committing!)

Suites:
  golden     every example and Turing program must print exactly what is saved in tests/golden/
  turing     the Turing-completeness programs must print their known answers
  determinism the same seed must always print the same bytes, whatever the Python hash seed
  errors     each mistake in tests/error_cases.py must give its exact friendly message and line
  fuzz       damaged copies of every example must give a clean error or finish, never crash or hang
  differential the plain grammar checker and the interpreter's parser must agree on every damaged copy too
  limits     the safety limits must stop runaway programs with a clear message
  saves      a save loaded at any choice point finishes the game exactly as the original run did
  rust       the Rust parser (core/) gives the same verdict and message as the Python checker on every input
  tools      `ley format` is stable and meaning-preserving, `ley fix` keeps behaviour, `import` is safe
  bench      a big simulation must finish inside a time budget
"""
import glob
import json
import os
import random
import signal
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, ".."))
sys.path.insert(0, os.path.join(ROOT, "proto"))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "tests"))

from ley_proto.interp import Config, Game, load_project  # noqa: E402
from ley_proto.parser import LeyError, parse_source  # noqa: E402
import check_grammar  # noqa: E402

UPDATE = "--update" in sys.argv


def projects(*roots):
    out = []
    for r in roots:
        out += sorted(d for d in glob.glob(os.path.join(ROOT, r)) if os.path.isdir(d))
    return out


def rel(p):
    return os.path.relpath(p, ROOT)


def play(path, seed=None):
    cfg, items = load_project(path)
    if seed is not None:
        cfg.seed = seed
    g = Game(cfg, items)
    g.run()
    return g


def transcript(path):
    g = play(path)
    return "\n".join(g.out) + f"\n[stop={g.stop} ending={g.ending!r} scenes={g.scene_count}]\n"


class Timeout(Exception):
    pass


def _alarm(_s, _f):
    raise Timeout()


def with_timeout(seconds, fn, *a):
    signal.signal(signal.SIGALRM, _alarm)
    signal.setitimer(signal.ITIMER_REAL, seconds)
    try:
        return fn(*a)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)


# ------------------------------------------------------------------ suites
def suite_golden():
    bad = 0
    n = 0
    for d in projects("examples/reference/*/*", "tests/turing/*", "tests/showcase/*"):
        n += 1
        name = rel(d).replace(os.sep, "__") + ".txt"
        gp = os.path.join(ROOT, "tests", "golden", name)
        try:
            got = transcript(d)
        except Exception as e:  # noqa: BLE001
            print(f"  FAIL {rel(d)}: {type(e).__name__}: {e}")
            bad += 1
            continue
        if UPDATE:
            with open(gp, "w", encoding="utf-8") as f:
                f.write(got)
            continue
        if not os.path.exists(gp):
            print(f"  FAIL {rel(d)}: no golden transcript yet (run with --update and review it)")
            bad += 1
            continue
        want = open(gp, encoding="utf-8").read()
        if want != got:
            bad += 1
            import difflib
            diff = list(difflib.unified_diff(want.splitlines(), got.splitlines(), "saved", "now", lineterm="", n=1))
            print(f"  FAIL {rel(d)}: output changed\n    " + "\n    ".join(diff[:14]))
    return bad, f"{n} transcripts" + (" rewritten" if UPDATE else "")


TURING_ANSWERS = {
    "minsky": "result 42 steps 313",
    "scene-machine": "result 42 steps 313",
    "brainf": "output codes 72 101 108 108 111 32 87 111 114 108 100 33 10",
    "turing-machine": "1011 + 1 = 1100_ in 8 steps",
    "rule110": ".......................#",
}


def suite_turing():
    bad = 0
    for name, needle in TURING_ANSWERS.items():
        out = "\n".join(play(os.path.join(ROOT, "tests", "turing", name)).out)
        if needle not in out:
            print(f"  FAIL {name}: expected a line `{needle}`")
            bad += 1
    # the scene machine must not use any loop word at all: the game loop alone is doing the computing
    src = open(os.path.join(ROOT, "tests", "turing", "scene-machine", "main.ley")).read()
    code = "\n".join(l for l in src.splitlines() if not l.lstrip().startswith("#"))
    for w in ("while ", "repeat ", "for each", "after ", "fn "):
        if w in code:
            print(f"  FAIL scene-machine uses `{w.strip()}`; it must compute with the game loop alone")
            bad += 1
    return bad, f"{len(TURING_ANSWERS)} machines"


def suite_determinism():
    bad = 0
    dirs = projects("examples/reference/*/complex", "tests/turing/*")
    for d in dirs:
        a, b = transcript(d), transcript(d)
        outs = set()
        for hs in ("0", "7", "random"):
            r = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "proto", "ley.py"), "run", d],
                               capture_output=True, text=True, env=dict(os.environ, PYTHONHASHSEED=hs))
            outs.add(r.stdout)
        if a != b or len(outs) != 1:
            print(f"  FAIL {rel(d)}: same seed gave different output (repeat-equal={a == b}, hash-seed-variants={len(outs)})")
            bad += 1
    # different seeds should be allowed to differ, but each one must be repeatable
    for d in projects("examples/reference/32-random-curves/complex", "examples/reference/31-cooldown-chance/complex"):
        for seed in (1, 2, 3, 99):
            a = "\n".join(play(d, seed).out)
            b = "\n".join(play(d, seed).out)
            if a != b:
                print(f"  FAIL {rel(d)} seed {seed}: not repeatable")
                bad += 1
    return bad, f"{len(dirs)} projects x 3 hash seeds"


def suite_errors():
    import error_cases
    bad = 0
    for name, src, want, line in error_cases.CASES:
        try:
            cfg = Config({})
            items = []
            for it in parse_source(src):
                items.extend(it if isinstance(it, list) else [it])
            g = Game(cfg, items)
            g.run()
            msg, ln = None, None
        except LeyError as e:
            msg, ln = str(e), e.line
        if msg is None:
            print(f"  FAIL {name}: no error was given")
            bad += 1
        elif want not in msg or (line is not None and ln != line):
            print(f"  FAIL {name}: wanted `{want}` on line {line}, got `{msg}` on line {ln}")
            bad += 1
    return bad, f"{len(error_cases.CASES)} cases"


# --- damaged copies of real programs
def mutate(src, rng):
    lines = src.split("\n")
    kind = rng.randrange(10)
    if not lines:
        return src
    i = rng.randrange(len(lines))
    if kind == 0 and lines:
        del lines[i]
    elif kind == 1:
        lines.insert(i, lines[rng.randrange(len(lines))])
    elif kind == 2 and len(lines) > 1:
        j = rng.randrange(len(lines))
        lines[i], lines[j] = lines[j], lines[i]
    elif kind == 3 and lines[i]:
        k = rng.randrange(len(lines[i]))
        lines[i] = lines[i][:k] + lines[i][k + 1:]
    elif kind == 4:
        k = rng.randrange(len(lines[i]) + 1)
        lines[i] = lines[i][:k] + rng.choice(list("(){}[]\"':%#,.<>=!?@$\\|~;")) + lines[i][k:]
    elif kind == 5:
        lines[i] = "  " + lines[i]
    elif kind == 6:
        lines[i] = lines[i].lstrip(" ")
    elif kind == 7:
        words = ["if", "else", "unless", "while", "repeat", "hub", "when", "after", "gains", "lasting", "until", "fire", "every", "stop", "skip",
                 "chance", "cooldown", "tag", "scene", "rule", "entity", "match", "for each", "where", "by", "??", "..", "100%", "0", "-1", "999999999999"]
        lines[i] = lines[i] + " " + rng.choice(words)
    elif kind == 8:
        return "\n".join(lines)[:rng.randrange(len(src) + 1)]
    else:
        k = rng.randrange(len(lines[i]) + 1)
        lines[i] = lines[i][:k] + "\t" + lines[i][k:]
    return "\n".join(lines)


def fuzz_sources():
    out = []
    for p in sorted(glob.glob(os.path.join(ROOT, "examples", "reference", "*", "*"))):
        if os.path.isdir(p):
            fs = sorted(glob.glob(os.path.join(p, "**", "*.ley"), recursive=True))
            if len(fs) == 1:
                out.append((rel(fs[0]), open(fs[0], encoding="utf-8").read()))
    return out


def run_text(src, limited=True):
    cfg = Config({"limits": {"loop_rounds": 2000, "hub_rounds": 50, "settle_rounds": 30, "scenes": 200, "output_chars": 100000}} if limited else {})
    items = []
    for it in parse_source(src):
        items.extend(it if isinstance(it, list) else [it])
    g = Game(cfg, items)
    g.run()


def suite_fuzz(per_file=12):
    rng = random.Random(20260101)
    bad = n = 0
    seen = set()
    for name, src in fuzz_sources():
        for _ in range(per_file):
            m = src
            for _k in range(rng.randrange(1, 4)):
                m = mutate(m, rng)
            if m in seen:
                continue
            seen.add(m)
            n += 1
            try:
                with_timeout(10, run_text, m)
            except LeyError as e:
                if not str(e).strip():
                    print(f"  FAIL {name}: an error with no message")
                    bad += 1
            except Timeout:
                print(f"  FAIL {name}: hang (10 s) on a damaged copy")
                bad += 1
                open(f"/tmp/ley-fuzz-hang-{n}.ley", "w").write(m)
            except Exception as e:  # noqa: BLE001
                print(f"  FAIL {name}: crash {type(e).__name__}: {e}")
                bad += 1
                open(f"/tmp/ley-fuzz-crash-{n}.ley", "w").write(m)
    return bad, f"{n} damaged programs"


def suite_differential(per_file=12):
    rng = random.Random(777)
    bad = n = 0
    for name, src in fuzz_sources():
        variants = [src]
        for _ in range(per_file):
            m = src
            for _k in range(rng.randrange(1, 3)):
                m = mutate(m, rng)
            variants.append(m)
        for m in variants:
            n += 1

            def verdict(fn):
                try:
                    with_timeout(10, fn, m)
                    return None
                except LeyError as e:
                    return str(e)
                except Timeout:
                    return "TIMEOUT"
                except Exception as e:  # noqa: BLE001
                    return f"CRASH {type(e).__name__}: {e}"
            a = verdict(check_grammar.check)
            b = verdict(parse_source)
            if (a is None) != (b is None) or (a or "").startswith(("CRASH", "TIMEOUT")) or (b or "").startswith(("CRASH", "TIMEOUT")):
                bad += 1
                open(f"/tmp/ley-diff-{bad}.ley", "w").write(m)
                print(f"  FAIL {name}: checker={a!r} parser={b!r}  (saved /tmp/ley-diff-{bad}.ley)")
    return bad, f"{n} programs through both parsers"


def _run_game(src):
    cfg = Config({"limits": {"scenes": 200}})
    items = []
    for it in parse_source(src):
        items.extend(it if isinstance(it, list) else [it])
    g = Game(cfg, items)
    g.run()
    return g


def suite_limits():
    cases = {
        "endless while": ('x: int = 0\nscene a\n  when true\n  while true\n    x += 1\n', "`while`"),
        "endless hub": ('x: int = 0\nscene a\n  when true\n  hub\n    "again"\n      x = 1\n', "hub"),
        "runaway recursion": ('fn f(n)\n  return f(n + 1)\nscene a\n  when true\n  y = f(1)\n', "too deeply"),
        "trigger loop": ('a: int = 0\nb: int = 0\nscene p\n  whenever a > b\n  b = a + 1\nscene q\n  whenever b > a\n  a = b + 1\nscene s\n  when true\n  a = 1\n', "keep firing"),
        "endless print": ('scene a\n  when true\n  while true\n    "spam spam spam spam spam spam"\n', None),
    }
    bad = 0
    for name, (src, want) in cases.items():
        try:
            if name == "trigger loop":
                g = with_timeout(20, lambda: _run_game(src))
                if g.stop != "runaway":
                    print(f"  FAIL {name}: expected a runaway stop, got {g.stop}")
                    bad += 1
                continue
            with_timeout(20, run_text, "y: int = 0\n" + src if "y = f" in src else src)
            print(f"  FAIL {name}: ran to the end instead of being stopped")
            bad += 1
        except LeyError as e:
            if want and want not in str(e):
                print(f"  FAIL {name}: message was `{e}`")
                bad += 1
        except Timeout:
            print(f"  FAIL {name}: hung")
            bad += 1
        except Exception as e:  # noqa: BLE001
            print(f"  FAIL {name}: crash {type(e).__name__}: {e}")
            bad += 1
    # raising a limit in ley.toml must really lift it
    src = 'x: int = 0\nscene a\n  when true\n  while x < 5000\n    x += 1\n  finish_game "ok"\n'
    items = []
    for it in parse_source(src):
        items.extend(it if isinstance(it, list) else [it])
    low = Game(Config({"limits": {"loop_rounds": 100}}), list(items))
    try:
        low.run()
        print("  FAIL low loop_rounds was not enforced")
        bad += 1
    except LeyError:
        pass
    high = Game(Config({"limits": {"loop_rounds": 100000}}), list(items))
    high.run()
    if high.ending != "ok":
        print("  FAIL raised loop_rounds did not lift the limit")
        bad += 1
    return bad, f"{len(cases) + 2} cases"


def suite_bench(budget=60.0):
    n_chars, days = 300, 365
    lines = ["entity Npc", "  mood: int = 50", "  gold: int = 10", ""]
    for i in range(n_chars):
        lines += [f"Npc c{i}", f"  mood = {i % 100}", ""]
    lines += ["total: int = 0", "rule drift", "  every day", "    for each n in Npc where n.mood < 90", "      n.mood += 1",
              "    total = sum(n.gold for n in Npc)", "", "scene sim", "  when day < %d" % days, "  takes 1 day", "  continue", "",
              "scene end", "  priority 10", "  when day >= %d" % days,
              '  "mood sum {sum(n.mood for n in Npc)}"', '  finish_game "Done"', ""]
    src = "\n".join(lines)
    t = time.time()
    try:
        cfg = Config({"limits": {"loop_rounds": 10_000_000, "scenes": 100000},
                      "time": {"tick": "day", "units": {"week": 7}}})
        items = []
        for it in parse_source(src):
            items.extend(it if isinstance(it, list) else [it])
        g = Game(cfg, items)
        with_timeout(budget + 30, g.run)
        if g.ending != "Done":
            print(f"  FAIL bench did not reach its ending (stop={g.stop})")
            return 1, "no ending"
    except LeyError as e:
        print(f"  FAIL bench program: {e}")
        return 1, "program error"
    dt = time.time() - t
    note = f"{n_chars} characters x {days} days in {dt:.1f}s (budget {budget:.0f}s)"
    if dt > budget:
        print(f"  FAIL too slow: {note}")
        return 1, note
    return 0, note


def suite_tools():
    """ley format, ley fix and import."""
    import shutil
    import tempfile
    from ley_proto.formatter import format_text, fix_text
    from ley_proto.analysis import build_graph
    bad = n = 0
    # format: stable (twice gives the same text), never changes the tokens (checked inside), never changes the output
    for d in projects("examples/reference/*/*", "tests/turing/*"):
        for fp in sorted(glob.glob(os.path.join(d, "**", "*.ley"), recursive=True)):
            n += 1
            src = open(fp, encoding="utf-8").read()
            try:
                once = format_text(src)
                twice = format_text(once)
            except LeyError as e:
                print(f"  FAIL format {rel(fp)}: {e}")
                bad += 1
                continue
            if once != twice:
                print(f"  FAIL format {rel(fp)}: not idempotent")
                bad += 1
    messy = "\n\n\nentity Npc   \n  mood: int = 5\n\n\n\nscene a  \n  when true   \n  finish_game \"x\"   \n\n\n"
    clean = format_text(messy)
    if clean != 'entity Npc\n  mood: int = 5\n\nscene a\n  when true\n  finish_game "x"\n':
        print(f"  FAIL format of a messy file gave {clean!r}")
        bad += 1
    # format and fix keep a project's output the same
    for name in ("43-suggestions/complex", "43-suggestions/simple-1", "36-unless-shorthand/complex", "33-queries/complex"):
        src_dir = os.path.join(ROOT, "examples", "reference", name)
        tmp = tempfile.mkdtemp()
        dst = os.path.join(tmp, "p")
        shutil.copytree(src_dir, dst)
        before = transcript(dst)
        r = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "proto", "ley.py"), "format", dst], capture_output=True, text=True)
        r2 = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "proto", "ley.py"), "fix", dst], capture_output=True, text=True)
        after = transcript(dst)
        n += 1
        if r.returncode or r2.returncode or before != after:
            print(f"  FAIL format/fix changed the behaviour of {name}: {r.stderr or r2.stderr}")
            bad += 1
        g = Game(*load_project(dst)[:1], load_project(dst)[1])
        left = [w["code"] for w in build_graph(g)["warnings"] if w["code"] in ("S001", "S003", "S004")]
        if left:
            print(f"  FAIL after `ley fix`, {name} still has {left}")
            bad += 1
        shutil.rmtree(tmp)
    # rename: same behaviour after, refuses a clash with a field, dry-run changes nothing
    tmp = tempfile.mkdtemp()
    dst = os.path.join(tmp, "p")
    shutil.copytree(os.path.join(ROOT, "tests", "showcase", "tideglass"), dst)
    before = transcript(dst)
    ley = [sys.executable, "-I", os.path.join(ROOT, "proto", "ley.py")]
    dry = subprocess.run(ley + ["rename", dst, "luck", "fortune", "--dry-run"], capture_output=True, text=True)
    same = transcript(dst) == before and "fortune" not in open(os.path.join(dst, "world", "setup.ley"), encoding="utf-8").read()
    real = subprocess.run(ley + ["rename", dst, "luck", "fortune"], capture_output=True, text=True)
    clash = subprocess.run(ley + ["rename", dst, "coin", "gold"], capture_output=True, text=True)
    syms = subprocess.run(ley + ["symbols", dst, "--json"], capture_output=True, text=True)
    n += 1
    if dry.returncode or not same or real.returncode or transcript(dst) != before or clash.returncode == 0 or "field" not in clash.stdout or '"fortune"' not in syms.stdout:
        print(f"  FAIL rename: dry={dry.returncode} same={same} real={real.returncode} clash={clash.stdout.strip()[:80]}")
        bad += 1
    shutil.rmtree(tmp)
    # lint: typos are found (with a hint), nothing is flagged in any example or the showcase (it is generous on purpose)
    from ley_proto.analysis import undefined_names
    from ley_proto.interp import load_project as _lp
    ty = tempfile.mkdtemp()
    open(os.path.join(ty, "main.ley"), "w").write(
        'gold: int = 5\nscene s\n  when true\n  once\n  let total = gold + 1\n  golld += 1\n  "{goldd} {total} {totl}"\n  call nowhere\n  finish_game "x"\n')
    r5 = subprocess.run(ley + ["lint", ty, "--json"], capture_output=True, text=True)
    n += 1
    try:
        found = {(p["line"], p["code"]) for p in json.loads(r5.stdout)["problems"]}
    except ValueError:
        found = set()
    if found != {(6, "N001"), (7, "N001"), (8, "N002")} or "did you mean `gold`" not in r5.stdout or r5.returncode != 1:
        print(f"  FAIL lint did not find the typos: {sorted(found)}")
        bad += 1
    shutil.rmtree(ty)
    for d in projects("examples/reference/*/*", "tests/turing/*", "tests/showcase/*"):
        cfg0, items0 = _lp(d)
        hits = undefined_names(Game(cfg0, items0), items0)
        n += 1
        if hits:
            print(f"  FAIL lint flags a name in {d}: {hits[0]['name']} line {hits[0]['line']}")
            bad += 1
    # build-rules: setup tables become the same rules in Python and Rust; cells stay plain data; errors name the file and row
    exe = rust_cli()
    sp = tempfile.mkdtemp()
    os.makedirs(os.path.join(sp, "setup"))
    open(os.path.join(sp, "ley.toml"), "w").write('[project]\nname = "s"\nseed = 1\n[time]\ntick = "day"\n')
    open(os.path.join(sp, "main.ley"), "w").write(
        'hunger: int = 0\nhp: int = 20\n\nscene wait\n  when day < 5\n  "Day {day}: {lamp.label} {lamp.price} {cave.danger} {lamp.weight}"\n  continue\n\n'
        'scene done\n  when day >= 5\n  "hp {hp}"\n  finish_game "Done"\n')
    open(os.path.join(sp, "setup", "Item.csv"), "w").write('id,price,label,magic,weight\nlamp,10,"A lamp, {gold} | \\\\ ""q""",true,1.5\nrope,4,Rope,false,\n')
    open(os.path.join(sp, "setup", "Place.toml"), "w").write('[harbour]\ndanger = 2\n\n[cave]\ndanger = 7\n')
    open(os.path.join(sp, "setup", "rules.csv"), "w").write('name,when,do\nhunger_grows,every day,hunger += 1\nstarve,whenever hunger > 2,hp -= 5\nstarve,whenever hunger > 2,"""You starve."""\n')
    open(os.path.join(sp, "setup", "config.toml"), "w").write('[project]\nseed = 9\n')
    outs, gens = [], []
    for cmd in (ley, [exe] if exe else None):
        if cmd is None:
            continue
        shutil.rmtree(os.path.join(sp, "generated"), ignore_errors=True)
        r1 = subprocess.run(cmd + ["build-rules", sp], capture_output=True, text=True)
        gens.append(open(os.path.join(sp, "generated", "rules.ley")).read() if r1.returncode == 0 else r1.stderr)
        r2 = subprocess.run(cmd + ["run", sp], capture_output=True, text=True)
        outs.append(r2.stdout)
    n += 1
    if "{gold}" not in outs[0] or "You starve." not in outs[0] or "hp 15" not in outs[0] or "\\{gold\\}" not in gens[0]:
        print("  FAIL build-rules: the rules or the plain-text cells did not come out right")
        bad += 1
    if len(outs) == 2:
        n += 1
        if outs[0] != outs[1] or gens[0] != gens[1]:
            print("  FAIL build-rules: Python and Rust differ")
            bad += 1
    # the generated folder is a preview: loading ignores it, and editing it changes nothing
    open(os.path.join(sp, "generated", "rules.ley"), "a").write("scene junk\n  when true\n  finish_game \"junk\"\n")
    n += 1
    if subprocess.run(ley + ["run", sp], capture_output=True, text=True).stdout != outs[0]:
        print("  FAIL build-rules: the generated folder was read when the project loaded")
        bad += 1
    for fname, body, want in (("Item.csv", "id,price\nlamp,1\nlamp,2\n", "used twice"), ("Item.csv", "name,price\nlamp,1\n", "must be called `id`"),
                              ("Item.csv", "id,if\nlamp,1\n", "a word Ley uses"), ("Item.csv", "id,price:int\nlamp,ten\n", "is not a int"),
                              ("rules.csv", "name,when,do\nr,sometimes,x += 1\n", "must start with `every`"),
                              ("rules.csv", "name,when,do\nr,every day,hunger +=\n", "do not read as Ley")):
        for f in os.listdir(os.path.join(sp, "setup")):
            os.remove(os.path.join(sp, "setup", f))
        open(os.path.join(sp, "setup", fname), "w").write(body)
        for cmd in (ley, [exe] if exe else None):
            if cmd is None:
                continue
            n += 1
            r3 = subprocess.run(cmd + ["run", sp], capture_output=True, text=True)
            if want not in r3.stderr or r3.returncode == 0:
                print(f"  FAIL build-rules error `{want}` ({os.path.basename(cmd[-1])}): {r3.stderr.strip()[:90]}")
                bad += 1
    shutil.rmtree(sp)
    # import: errors and name safety
    tmp = tempfile.mkdtemp()
    os.makedirs(os.path.join(tmp, "libs"))

    def project(main, lib=None):
        open(os.path.join(tmp, "main.ley"), "w").write(main)
        if lib is not None:
            open(os.path.join(tmp, "libs", "a.ley"), "w").write(lib)
        cfg, items = load_project(tmp)
        g = Game(cfg, items)
        g.run()
        return g
    cases = [
        ("import a\nscene s\n  when true\n  \"{a.y}\"\n  finish_game \"x\"\n", "x: int = 1\n", "nothing called `y`"),
        ("import nope\nscene s\n  when true\n  finish_game \"x\"\n", "x: int = 1\n", "cannot find library"),
        ("import a\nscene s\n  when true\n  finish_game \"x\"\n", "x: int = 1\nfn f(x)\n  return x\n", "rename one"),
        ("import a\nimport a\nscene s\n  when true\n  finish_game \"x\"\n", "x: int = 1\n", "used twice"),
    ]
    for main, lib, want in cases:
        n += 1
        try:
            project(main, lib)
            print(f"  FAIL import: no error for `{want}`")
            bad += 1
        except LeyError as e:
            if want not in str(e):
                print(f"  FAIL import: wanted `{want}`, got `{e}`")
                bad += 1
    g = project('import a\nx: int = 5\nscene s\n  when true\n  "{x} {a.x}"\n  finish_game "x"\n', "x: int = 1\n")
    n += 1
    if "5 1" not in "\n".join(g.out):
        print("  FAIL import: a library variable clashed with the game's own")
        bad += 1
    shutil.rmtree(tmp)
    return bad, f"{n} checks"


def rust_binary():
    exe = os.path.join(ROOT, "core", "target", "release", "ley-check")
    if os.path.exists(exe):
        return exe
    try:
        r = subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=os.path.join(ROOT, "core"), capture_output=True, text=True)
    except FileNotFoundError:
        return None
    return exe if r.returncode == 0 and os.path.exists(exe) else None


def suite_rust(per_file=40):
    """The Rust parser (core/) must give the same verdict AND the same message as tools/check_grammar.py on every input."""
    import tempfile
    exe = rust_binary()
    if exe is None:
        print("  SKIPPED: cargo is not available or the Rust core did not build")
        return 0, "skipped"
    rng = random.Random(4242)
    corpus = []
    for p in glob.glob(os.path.join(ROOT, "examples", "**", "*.ley"), recursive=True) + glob.glob(os.path.join(ROOT, "tests", "**", "*.ley"), recursive=True):
        corpus.append(open(p, encoding="utf-8").read())
    corpus += list(check_grammar.GOOD.values()) + [v[0] for v in check_grammar.BAD.values()]
    base = list(corpus)
    for src in base:
        for _ in range(per_file // 8 if len(src) < 400 else per_file // 4):
            m = src
            for _k in range(rng.randrange(1, 4)):
                m = mutate(m, rng)
            corpus.append(m)
    tmp = tempfile.mkdtemp()
    paths = []
    for n, src in enumerate(corpus):
        fp = os.path.join(tmp, f"c{n}.ley")
        with open(fp, "w", encoding="utf-8", newline="") as f:
            f.write(src)
        paths.append(fp)
    bad = 0
    for a in range(0, len(paths), 400):
        chunk = paths[a:a + 400]
        r = subprocess.run([exe] + chunk, capture_output=True, text=True)
        lines = r.stdout.splitlines()
        if len(lines) != len(chunk):
            print(f"  FAIL the Rust checker printed {len(lines)} lines for {len(chunk)} files")
            bad += 1
            continue
        for fp, line in zip(chunk, lines):
            try:
                check_grammar.check(open(fp, encoding="utf-8", newline="").read())
                want = f"ok    {fp}"
            except LeyError as e:
                want = f"error {fp}: {e}"
            if want != line:
                bad += 1
                if bad <= 8:
                    keep = f"/tmp/ley-rust-diff-{bad}.ley"
                    open(keep, "w", encoding="utf-8", newline="").write(open(fp, encoding="utf-8", newline="").read())
                    print(f"  FAIL python says `{want[len(fp) + 7:] if want.startswith('error') else 'ok'}`, rust says "
                          f"`{line[len(fp) + 7:] if line.startswith('error') else 'ok'}` (saved {keep})")
    return bad, f"{len(corpus)} inputs agree between Python and Rust"


def suite_saves():
    """A save is the seed plus the player's choices. Loading it at ANY choice point and finishing the game the same way
    must end exactly where the original run ended."""
    import json
    import tempfile
    bad = n = 0
    ley = os.path.join(ROOT, "proto", "ley.py")
    tmp = tempfile.mkdtemp()
    names = ["tests/showcase/tideglass", "examples/reference/44-goal-testing/complex", "examples/reference/02-hubs/complex"]
    for name in names:
        path = os.path.join(ROOT, name)
        if not os.path.isdir(path):
            continue
        for seed in (3, 11):
            full = os.path.join(tmp, "full.json")
            r = subprocess.run([sys.executable, "-I", ley, "run", path, "--seed", str(seed), "--save", full], capture_output=True, text=True)
            last = [l for l in r.stdout.splitlines() if l.startswith("[")][-1]
            data = json.load(open(full))
            ch = data["choices"]
            cuts = sorted({0, 1, len(ch) // 2, max(len(ch) - 1, 0)} & set(range(len(ch) + 1))) if ch else []
            for k in cuts:
                n += 1
                part = dict(data, choices=ch[:k])
                json.dump(part, open(os.path.join(tmp, "part.json"), "w"))
                rest = "".join(f"{c}\n" for c in ch[k:])
                r2 = subprocess.run([sys.executable, "-I", ley, "run", path, "--load", os.path.join(tmp, "part.json")],
                                    input=rest, capture_output=True, text=True)
                last2 = [l for l in r2.stdout.splitlines() if l.startswith("[")][-1:] or ["(none)"]
                if last2[0] != last:
                    print(f"  FAIL {name} seed {seed} resumed after {k}/{len(ch)} choices: `{last2[0]}` instead of `{last}`")
                    bad += 1
    # a save made for a different version of the game is refused
    import shutil
    proj = os.path.join(tmp, "p")
    shutil.copytree(os.path.join(ROOT, "tests", "showcase", "tideglass"), proj)
    s0 = os.path.join(tmp, "s0.json")
    subprocess.run([sys.executable, "-I", ley, "run", proj, "--seed", "1", "--save", s0], capture_output=True, text=True)
    open(os.path.join(proj, "extra.ley"), "w").write("# changed\n")
    # (a save that carries option texts is migrated instead; one without them, from an older version, is refused)
    old_style = json.load(open(s0))
    old_style.pop("picks", None)
    json.dump(old_style, open(s0, "w"))
    r3 = subprocess.run([sys.executable, "-I", ley, "run", proj, "--load", s0], capture_output=True, text=True)
    n += 1
    if "has changed" not in r3.stderr:
        print("  FAIL a save for a changed game was not refused")
        bad += 1
    # Back, named slots, checkpoints, migration and answer cleaning: Python and Rust must print the same
    exe = rust_cli()
    live = os.path.join(tmp, "live")
    os.makedirs(live)
    open(os.path.join(live, "ley.toml"), "w").write('[project]\nname = "live"\nseed = 1\n\n[renamed]\n"Old door" = "New door"\n')
    open(os.path.join(live, "main.ley"), "w").write(
        'scene start\n  when true\n  once\n  "You wake."\n  choice\n    "Left path"\n      "Left."\n    "Old door"\n      "Door."\n'
        '  checkpoint("mid")\n  let who = ask("Name?", ["Sam"])\n  "Hi {who}."\n  choice\n    "Go on"\n      "On."\n    "Stay"\n      "Stay."\n  finish_game "Done"\n')
    script = "2\nBob\x1b[31m\x07\nsave a\nsave ../evil\nsaves\ncheckpoints\nback\n1\nAl\nback mid\nNed\n1\nn\n"
    outs = []
    for cmd in ([sys.executable, "-I", ley, "run", live, "--play"], [exe, "run", live, "--play"] if exe else None):
        if cmd is None:
            continue
        shutil.rmtree(os.path.join(live, ".ley-saves"), ignore_errors=True)
        r4 = subprocess.run(cmd, input=script, capture_output=True, text=True)
        outs.append((r4.stdout, open(os.path.join(live, ".ley-saves", "a.leysave")).read() if os.path.exists(os.path.join(live, ".ley-saves", "a.leysave")) else ""))
    n += 1
    out0 = outs[0][0]
    if "\x1b" in out0 or "Hi Bob[31m" not in out0 or "letters, digits" not in out0 or "going back" not in out0 or "saves: a" not in out0 or "checkpoints: mid" not in out0:
        print("  FAIL prompt commands (back, save NAME, checkpoints, answer cleaning) did not behave")
        bad += 1
    if len(outs) == 2:
        n += 1
        if outs[0] != outs[1]:
            print("  FAIL Python and Rust differ on back, save slots and answer cleaning")
            bad += 1
    # an edited game: a renamed option follows [renamed]; a removed one stops the replay and hands control to the player
    saved = os.path.join(live, ".ley-saves", "a.leysave")
    text = open(os.path.join(live, "main.ley")).read()
    for label, edit, want in (("renamed", text.replace('"Old door"', '"New door"'), "> New door"),
                              ("removed", text.replace('"Old door"', '"Window"'), "the option")):
        open(os.path.join(live, "main.ley"), "w").write(edit)
        got = []
        for cmd in ([sys.executable, "-I", ley, "run", live, "--load", saved], [exe, "run", live, "--load", saved] if exe else None):
            if cmd is None:
                continue
            got.append(subprocess.run(cmd, input="1\n1\n", capture_output=True, text=True).stdout)
        n += 1
        if want not in got[0] or (len(got) == 2 and got[0] != got[1]):
            print(f"  FAIL migrating a save after an option was {label}")
            bad += 1
    shutil.rmtree(tmp)
    return bad, f"{n} save/load checks"


def rust_cli():
    exe = os.path.join(ROOT, "core", "target", "release", "ley")
    if not os.path.exists(exe):
        try:
            subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=os.path.join(ROOT, "core"), capture_output=True, text=True)
        except FileNotFoundError:
            return None
    return exe if os.path.exists(exe) else None


def _rust_play(exe, path, timeout=30):
    """Returns (transcript or None, error text or None) from the Rust `ley run --transcript`."""
    r = subprocess.run([exe, "run", path, "--transcript"], capture_output=True, text=True, timeout=timeout)
    if r.returncode == 0:
        return r.stdout, None
    return None, r.stderr.strip().removeprefix("error: ")


def suite_showcase():
    """The big multi-file example game (tests/showcase/tideglass) uses every feature. Many random playthroughs
    must never hit an error, and every one of its scenes must be reachable (so every feature gets exercised)."""
    bad = 0
    for d in projects("tests/showcase/*"):
        r = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "proto", "ley.py"), "test", d, "--runs", "300"], capture_output=True, text=True)
        out = r.stdout
        if r.returncode != 0 or "hit an error" in out:
            bad += 1
            print(f"  FAIL {rel(d)}: some playthroughs hit an error")
        if "Never reached" in out:
            bad += 1
            print(f"  FAIL {rel(d)}: {[l for l in out.splitlines() if 'Never reached' in l][0]}")
        for code in ("T0", "F0"):
            if any(l.strip().startswith(code) for l in out.splitlines()):
                bad += 1
                print(f"  FAIL {rel(d)}: unexpected warning in `ley test` output")
    return bad, f"{len(projects('tests/showcase/*'))} game(s), 300 playthroughs each"


def suite_rustrun(per_file=12):
    """The Rust runtime must play every program exactly as the Python reference does: same transcript, same errors."""
    import tempfile
    import shutil
    exe = rust_cli()
    if exe is None:
        print("  SKIPPED: cargo is not available or the Rust core did not build")
        return 0, "skipped"
    bad = n = 0
    # 1. every example and Turing program against its saved transcript
    for d in projects("examples/reference/*/*", "tests/turing/*", "tests/showcase/*"):
        n += 1
        name = rel(d).replace(os.sep, "__") + ".txt"
        want = open(os.path.join(ROOT, "tests", "golden", name), encoding="utf-8").read()
        got, e = _rust_play(exe, d, 120)
        if got != want:
            bad += 1
            print(f"  FAIL {rel(d)}: Rust transcript differs ({e or 'see tests/golden'})")
    # 1b. `ley test` reports (many random playthroughs) must be identical in Python and Rust
    ley_py = os.path.join(ROOT, "proto", "ley.py")
    for d in projects("examples/reference/*/*"):
        n += 1
        a = subprocess.run([exe, "test", d, "--runs", "15"], capture_output=True, text=True).stdout
        b = subprocess.run([sys.executable, "-I", ley_py, "test", d, "--runs", "15"], capture_output=True, text=True).stdout
        if a != b:
            bad += 1
            print(f"  FAIL {rel(d)}: `ley test` report differs between Python and Rust")
    # 1c. save files: same bytes from both tools, and each loads the other's
    import tempfile
    sv = tempfile.mkdtemp()
    for d in projects("examples/reference/*/*"):
        n += 1
        fr, fp_ = os.path.join(sv, "r.save"), os.path.join(sv, "p.save")
        for f in (fr, fp_):
            if os.path.exists(f):
                os.remove(f)
        subprocess.run([exe, "run", d, "--seed", "5", "--save", fr], capture_output=True, text=True)
        subprocess.run([sys.executable, "-I", ley_py, "run", d, "--seed", "5", "--save", fp_], capture_output=True, text=True)
        same = os.path.exists(fr) and os.path.exists(fp_) and open(fr, "rb").read() == open(fp_, "rb").read()
        a = subprocess.run([exe, "run", d, "--load", fp_], capture_output=True, text=True, stdin=subprocess.DEVNULL).stdout if same else ""
        b = subprocess.run([sys.executable, "-I", ley_py, "run", d, "--load", fr], capture_output=True, text=True, stdin=subprocess.DEVNULL).stdout if same else ""
        if not same or a != b:
            bad += 1
            print(f"  FAIL {rel(d)}: save files differ between Python and Rust, or one cannot load the other's")
    shutil.rmtree(sv)
    # 1d. `ley format` on messy copies (stray spaces, blank lines, CRLF) must write the same bytes in both tools
    rnd = random.Random(3)
    for d in projects("examples/reference/*/*"):
        mf = os.path.join(d, "main.ley")
        if not os.path.exists(mf):
            continue
        src = open(mf, encoding="utf-8").read()
        for k in (1, 2, 3):
            out = []
            for l in src.split("\n"):
                if l == "" and rnd.random() < 0.3:
                    continue
                out.append(l + (" " * rnd.randint(1, 3) if rnd.random() < 0.2 else ""))
                if rnd.random() < 0.1:
                    out.append("")
            if k == 3:
                out = [l + "\r" for l in out]
            text = "\n".join(out)
            n += 1
            res = []
            for cmd in ([exe, "format"], [sys.executable, "-I", ley_py, "format"]):
                t = tempfile.mkdtemp()
                with open(os.path.join(t, "main.ley"), "w", newline="", encoding="utf-8") as f:
                    f.write(text)
                r = subprocess.run(cmd + [t], capture_output=True, text=True)
                res.append((r.stdout.split()[0] if r.stdout.split() else r.stderr[:40], open(os.path.join(t, "main.ley"), newline="", encoding="utf-8").read(), r.returncode))
                shutil.rmtree(t)
            if res[0] != res[1]:
                bad += 1
                print(f"  FAIL {rel(d)}: `ley format` differs between Python and Rust")
    # 1e. `ley graph` (the branch map data) must be byte-identical, warnings included
    for d in projects("examples/reference/*/*", "tests/turing/*", "tests/showcase/*"):
        n += 1
        ra = subprocess.run([exe, "graph", d], capture_output=True, text=True)
        rb = subprocess.run([sys.executable, "-I", ley_py, "graph", d], capture_output=True, text=True)
        if (ra.stdout, ra.stderr) != (rb.stdout, rb.stderr):
            bad += 1
            print(f"  FAIL {rel(d)}: `ley graph` differs between Python and Rust")
    # 1f. `ley fix` (and `--check`) must print the same and rewrite the same bytes
    for d in projects("examples/reference/*/*"):
        for mode in ([], ["--check"]):
            n += 1
            outs = []
            for tool in ("rust", "python"):
                t = tempfile.mkdtemp()
                shutil.copytree(d, os.path.join(t, "proj"))
                cmd = [exe, "fix", "proj"] + mode if tool == "rust" else [sys.executable, "-I", ley_py, "fix", "proj"] + mode
                r = subprocess.run(cmd, cwd=t, capture_output=True, text=True)
                files = {f: open(os.path.join(t, "proj", f), newline="", encoding="utf-8").read() for f in sorted(os.listdir(os.path.join(t, "proj"))) if f.endswith(".ley")}
                outs.append((r.stdout, r.returncode, files))
                shutil.rmtree(t)
            if outs[0] != outs[1]:
                bad += 1
                print(f"  FAIL {rel(d)} {' '.join(mode)}: `ley fix` differs between Python and Rust")
    # 1g. `ley test --goal` (the choice search) must find the same path, or fail the same way
    import json as _json
    for d in projects("examples/reference/*/*"):
        gj = subprocess.run([sys.executable, "-I", ley_py, "graph", d], capture_output=True, text=True).stdout
        sc = [x["name"] for x in _json.loads(gj or "{}").get("nodes", []) if x["kind"] == "scene"]
        goals = (["scene:" + s for s in sc[:2]] + ["scene:" + sc[-1]] if sc else []) + ["ending:nope", "tag:nope", "bogus"]
        for goal in goals:
            n += 1
            outs = []
            for cmd in ([exe, "test", d], [sys.executable, "-I", ley_py, "test", d]):
                r = subprocess.run(cmd + ["--goal", goal, "--seeds", "2", "--limit", "40"], capture_output=True, text=True)
                outs.append((r.stdout, r.returncode))
            if outs[0] != outs[1]:
                bad += 1
                print(f"  FAIL {rel(d)} --goal {goal}: differs between Python and Rust")
    # 1h. `ley words` and `ley test --every-option` must print the same in both
    for d in projects("examples/reference/*/*"):
        for extra in (["words"], ["test", "--every-option", "--seeds", "2", "--limit", "60"]):
            n += 1
            outs = []
            for cmd in ([exe] + extra[:1] + [d] + extra[1:], [sys.executable, "-I", ley_py] + extra[:1] + [d] + extra[1:]):
                r = subprocess.run(cmd, capture_output=True, text=True)
                outs.append((r.stdout, r.returncode))
            if outs[0] != outs[1]:
                bad += 1
                print(f"  FAIL {rel(d)} {' '.join(extra)}: differs between Python and Rust")
    # 1i. typed answers: `--answer`, the answers stored in a save, and "Something else" pronouns agree in both
    for rel_d, extra in (("examples/reference/56-ask/complex", ["--answer", "Ines", "--answer", "Soot", "--seed", "4"]),
                         ("examples/reference/56-ask/complex", ["--answer", "a name that is far too long", "--answer", "Kit", "--answer", "Tom"]),
                         ("examples/reference/57-pronoun-picker/complex", ["--choices", "4", "--answer", "nonsense", "--answer", "xe/xem/xyr/xyrs/xemself/plural"])):
        d = os.path.join(ROOT, rel_d)
        n += 1
        saves = [os.path.join(tempfile.mkdtemp(), f"ans-{k}.json") for k in ("rs", "py")]
        outs = []
        for cmd, sv in (([exe, "run", d], saves[0]), ([sys.executable, "-I", ley_py, "run", d], saves[1])):
            r = subprocess.run(cmd + extra + ["--save", sv], capture_output=True, text=True)
            outs.append((r.stdout.replace(sv, "SAVE"), r.returncode))
        if outs[0] != outs[1] or open(saves[0]).read() != open(saves[1]).read():
            bad += 1
            print(f"  FAIL {rel_d} {' '.join(extra)}: Python and Rust differ (output or save file)")
        n += 1
        again = []
        for cmd, sv in (([exe, "run", d], saves[0]), ([sys.executable, "-I", ley_py, "run", d], saves[1])):
            r = subprocess.run(cmd + ["--load", sv], capture_output=True, text=True)
            again.append(r.returncode)
        if again != [0, 0]:
            bad += 1
            print(f"  FAIL {rel_d}: loading the save with answers failed {again}")
    # 2. the friendly-error cases
    import error_cases
    tmp = tempfile.mkdtemp()
    for name, src, want, line in error_cases.CASES:
        n += 1
        fp = os.path.join(tmp, "case.ley")
        with open(fp, "w", encoding="utf-8", newline="") as f:
            f.write(src)
        got, e = _rust_play(exe, fp)
        if e is None:
            bad += 1
            print(f"  FAIL {name}: Rust gave no error")
        elif want not in e or (line is not None and not e.startswith(f"line {line}:")):
            bad += 1
            print(f"  FAIL {name}: wanted `{want}` on line {line}, Rust says `{e}`")
    # 3. damaged copies of real programs: Python and Rust must agree on the output or on the error
    rng = random.Random(31337)
    toml = '[limits]\nloop_rounds = 2000\nhub_rounds = 50\nsettle_rounds = 30\nscenes = 200\noutput_chars = 100000\n'
    with open(os.path.join(tmp, "ley.toml"), "w") as f:
        f.write(toml)
    seen = set()
    for name, src in fuzz_sources():
        for k in range(per_file + 1):
            m = src
            if k:
                for _k in range(rng.randrange(1, 3)):
                    m = mutate(m, rng)
            if m in seen:
                continue
            seen.add(m)
            try:
                items = []
                for it in parse_source(m):
                    items.extend(it if isinstance(it, list) else [it])
            except LeyError as e:
                items = None
                perr = str(e)
            n += 1
            try:
                if items is None:
                    want, werr = None, perr
                    raise StopIteration
                g = Game(Config({"limits": {"loop_rounds": 2000, "hub_rounds": 50, "settle_rounds": 30, "scenes": 200, "output_chars": 100000}}), items)
                with_timeout(10, g.run)
                want, werr = "\n".join(g.out) + f"\n[stop={g.stop} ending={g.ending!r} scenes={g.scene_count}]\n", None
            except LeyError as e:
                want, werr = None, str(e)
            except StopIteration:
                pass
            except Timeout:
                continue
            except Exception:  # noqa: BLE001
                continue                      # a crash in the Python reference is its own bug, reported by `fuzz`
            fp = os.path.join(tmp, "fuzz.ley")
            with open(fp, "w", encoding="utf-8", newline="") as f:
                f.write(m)
            try:
                got, gerr = _rust_play(exe, fp)
            except subprocess.TimeoutExpired:
                got, gerr = None, "TIMEOUT"
            if gerr and "too large for the Rust core" in gerr:
                continue                      # known difference: Rust whole numbers are 64-bit, Python's are unbounded
            if got != want or gerr != werr:
                bad += 1
                keep = f"/tmp/ley-rustrun-{bad}.ley"
                with open(keep, "w", encoding="utf-8", newline="") as f:
                    f.write(m)
                if bad <= 10:
                    print(f"  FAIL {name}: python says `{werr or 'ok'}`, rust says `{gerr or 'ok'}` (saved {keep})")
    shutil.rmtree(tmp)
    return bad, f"{n} programs"


SUITES = {"showcase": suite_showcase, "golden": suite_golden, "turing": suite_turing, "determinism": suite_determinism, "errors": suite_errors,
          "fuzz": suite_fuzz, "differential": suite_differential, "limits": suite_limits, "tools": suite_tools, "rust": suite_rust, "rustrun": suite_rustrun, "saves": suite_saves, "bench": suite_bench}


def main():
    want = [a for a in sys.argv[1:] if not a.startswith("--")] or list(SUITES)
    total = 0
    for name in want:
        if name not in SUITES:
            print(f"unknown suite `{name}`; the suites are {', '.join(SUITES)}")
            return 2
        t = time.time()
        print(f"[{name}]")
        bad, note = SUITES[name]()
        total += bad
        print(f"  {'ok' if not bad else str(bad) + ' FAILED'}: {note} ({time.time() - t:.1f}s)")
    print("\nALL TESTS PASSED" if not total else f"\n{total} FAILURES")
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
