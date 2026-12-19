#!/usr/bin/env python3
"""Check every example in examples/reference: it must parse, run to an ending, and replay identically."""
import glob, os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..")
sys.path.insert(0, os.path.join(ROOT, "proto"))
from ley_proto.interp import Game, load_project  # noqa: E402
from ley_proto.parser import LeyError  # noqa: E402

def play(path):
    cfg, items = load_project(path)
    g = Game(cfg, items)
    g.run()
    return g

def main(only=None):
    bad = 0
    dirs = sorted(d for d in glob.glob(os.path.join(ROOT, "examples", "reference", "*", "*")) if os.path.isdir(d))
    for d in dirs:
        rel = os.path.relpath(d, os.path.join(ROOT, "examples", "reference"))
        if only and not any(o in rel for o in only):
            continue
        try:
            a, b = play(d), play(d)
            ok = a.stop == "finished" and a.out == b.out
            note = "" if ok else f"stop={a.stop} same={a.out == b.out}"
            warns = sorted({c for (c, _m) in a.warnings})
            print(f"{'ok  ' if ok else 'FAIL'} {rel:34s} ending={a.ending!r:24s} scenes={a.scene_count:3d} {('warn ' + ','.join(warns)) if warns else ''} {note}")
            bad += not ok
        except LeyError as e:
            print(f"FAIL {rel:34s} {e}")
            bad += 1
        except Exception as e:  # noqa: BLE001
            print(f"FAIL {rel:34s} {type(e).__name__}: {e}")
            bad += 1
    # the plain grammar checker must agree with the interpreter's parser
    files = glob.glob(os.path.join(ROOT, "examples", "reference", "**", "*.ley"), recursive=True)
    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "check_grammar.py")] + files, capture_output=True, text=True)
    disagree = [l for l in r.stdout.splitlines() if not l.startswith("ok")] + ([r.stderr] if r.stderr.strip() else [])
    for l in disagree:
        print("GRAMMAR", l)
    print(f"\n{len(dirs)} projects, {bad} failed, {len(disagree)} grammar complaints")
    return 1 if bad or disagree else 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
