#!/usr/bin/env python3
"""ley: command line for the Ley reference interpreter (a prototype).

  ley.py run   PROJECT [--seed N] [--choices 1,2,3] [--play]
  ley.py test  PROJECT [--runs N] [--json FILE]
  ley.py graph PROJECT [--out FILE]
"""
import argparse
import json
import os
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from ley_proto.analysis import build_graph  # noqa: E402
from ley_proto.interp import Game, load_project  # noqa: E402
from ley_proto.parser import LeyError  # noqa: E402


def make_game(path, seed=None, chooser=None, echo=None):
    cfg, items = load_project(path)
    if seed is not None:
        cfg.seed = seed
    return Game(cfg, items, chooser=chooser, echo=echo)


def scripted(choices):
    it = iter(choices)

    def pick(texts, game):
        try:
            k = next(it)
        except StopIteration:
            return game.rngs["player"].randrange(len(texts))
        return min(max(k - 1, 0), len(texts) - 1)
    return pick


def interactive(texts, game):
    for i, t in enumerate(texts, 1):
        print(f"  {i}. {t}")
        if game.hints and game.hints[i - 1]:
            print(f"       {game.hints[i - 1]}")
    while True:
        try:
            k = int(input("> "))
            if 1 <= k <= len(texts):
                return k - 1
        except ValueError:
            pass
        print("  Please type one of the numbers.")


def cmd_run(a):
    chooser = interactive if a.play else (scripted([int(x) for x in a.choices.split(",")]) if a.choices else None)
    g = make_game(a.project, a.seed, chooser, echo=print)
    g.run()
    print(f"\n[{g.stop}] ending: {g.ending}  ticks: {g.tick_no}  scenes: {g.scene_count}")
    for (code, msg), n in g.warnings.items():
        print(f"  {code}: {msg} (x{n})")
    return 0


def one_run(args):
    path, seed = args
    try:
        g = make_game(path, seed)
        g.run()
        return {"seed": seed, "stop": g.stop, "ending": g.ending, "ticks": g.tick_no,
                "scenes": dict(g.visits), "warnings": [[c, m, n] for (c, m), n in g.warnings.items()]}
    except LeyError as e:
        return {"seed": seed, "stop": "error", "error": str(e), "ending": None, "ticks": 0,
                "scenes": {}, "warnings": []}


def cmd_test(a):
    cfg, _ = load_project(a.project)
    seeds = [cfg.seed * 1000 + i for i in range(a.runs)]
    with ProcessPoolExecutor() as ex:
        results = list(ex.map(one_run, [(a.project, s) for s in seeds], chunksize=max(1, a.runs // 8)))
    endings = Counter(r["ending"] or r["stop"] for r in results)
    reach = Counter()
    for r in results:
        for s in r["scenes"]:
            reach[s] += 1
    warn = Counter()
    for r in results:
        for c, m, _ in r["warnings"]:
            warn[(c, m)] += 1
    errors = [r for r in results if r["stop"] == "error"]
    _, items = load_project(a.project)
    all_scenes = [i.name for i in items if type(i).__name__ == "SceneDecl"]
    print(f"{a.runs} playthroughs (random player)\n\nEndings:")
    for k, v in endings.most_common():
        print(f"  {v:5d}  {k}")
    print("\nScenes reached (playthroughs that saw them):")
    for s in all_scenes:
        print(f"  {reach.get(s, 0):5d}  {s}")
    never = [s for s in all_scenes if not reach.get(s)]
    if never:
        print("\nNever reached:", ", ".join(never))
    ticks = sorted(r["ticks"] for r in results)
    print(f"\nLength in ticks: min {ticks[0]}, median {ticks[len(ticks) // 2]}, max {ticks[-1]}")
    if warn:
        print("\nWarnings:")
        for (c, m), n in warn.most_common():
            print(f"  {c}: {m} (in {n} runs)")
    if errors:
        print(f"\n{len(errors)} runs hit an error. First: {errors[0]['error']} (seed {errors[0]['seed']})")
    if a.json:
        with open(a.json, "w") as f:
            json.dump({"runs": a.runs, "endings": endings, "reach": reach, "never": never,
                       "warnings": [[c, m, n] for (c, m), n in warn.items()]}, f, indent=2)
    return 1 if errors else 0


def cmd_graph(a):
    g = make_game(a.project)
    data = build_graph(g)
    text = json.dumps(data, indent=2)
    if a.out:
        with open(a.out, "w") as f:
            f.write(text)
        print(f"wrote {a.out}: {len(data['nodes'])} nodes, {len(data['edges'])} edges, {len(data['warnings'])} warnings")
    else:
        print(text)
    for w in data["warnings"]:
        print(f"{w['code']} line {w['line']}: {w['message']}", file=sys.stderr)
    return 0


def main():
    ap = argparse.ArgumentParser(prog="ley")
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("project")
    r.add_argument("--seed", type=int)
    r.add_argument("--choices")
    r.add_argument("--play", action="store_true")
    t = sub.add_parser("test")
    t.add_argument("project")
    t.add_argument("--runs", type=int, default=200)
    t.add_argument("--json")
    gr = sub.add_parser("graph")
    gr.add_argument("project")
    gr.add_argument("--out")
    a = ap.parse_args()
    try:
        return {"run": cmd_run, "test": cmd_test, "graph": cmd_graph}[a.cmd](a)
    except LeyError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
