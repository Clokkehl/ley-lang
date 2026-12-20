#!/usr/bin/env python3
"""ley: command line for the Ley reference interpreter (a prototype).

  ley.py run   PROJECT [--seed N] [--choices 1,2,3] [--play]
  ley.py test  PROJECT [--runs N] [--json FILE]
  ley.py test  PROJECT --goal ending:NAME|scene:NAME|tag:NAME [--seeds N] [--limit N]
  ley.py graph PROJECT [--out FILE]
  ley.py format PROJECT [--check]     tidy layout (never changes meaning)
  ley.py fix PROJECT [--check]        apply the linter's suggestions that can be done automatically
"""
import argparse
import json
import os
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from ley_proto.analysis import build_graph  # noqa: E402
from ley_proto.interp import Game, load_project, sheet_text, stats_text, ReloadSignal  # noqa: E402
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


SAVE_FORMAT = 1


def program_fingerprint(path):
    """A hash of every source file and ley.toml, so a save can tell when the game has changed since it was made."""
    import glob
    import hashlib
    h = hashlib.sha256()
    if os.path.isdir(path):
        gen = os.path.abspath(os.path.join(path, "generated")) + os.sep
        files = sorted(f for f in glob.glob(os.path.join(path, "**", "*.ley"), recursive=True) if not os.path.abspath(f).startswith(gen))
        files += [os.path.join(path, "ley.toml")]
        sd = os.path.join(path, "setup")
        if os.path.isdir(sd):
            files += [os.path.join(sd, f) for f in sorted(os.listdir(sd)) if f.endswith((".csv", ".toml"))]
    else:
        files = [path, os.path.join(os.path.dirname(path) or ".", "ley.toml")]
    for fp in files:
        if os.path.exists(fp):
            h.update(os.path.relpath(fp, path if os.path.isdir(path) else os.path.dirname(path) or ".").encode())
            h.update(open(fp, "rb").read())
    return h.hexdigest()


def write_save(path_out, project, g, seed):
    data = {"ley_save": SAVE_FORMAT, "seed": seed if seed is not None else g.cfg.seed, "choices": list(g.choice_log)}
    if g.answers_log:
        data["answers"] = list(g.answers_log)
    data["picks"] = list(g.pick_log)
    if g.checkpoints:
        data["checkpoints"] = [list(c) for c in g.checkpoints]
    data |= {"program": program_fingerprint(project), "tick": g.tick_no, "scenes": g.scene_count, "ending": g.ending}
    with open(path_out, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
        f.write("\n")


SLOT_RE = __import__("re").compile(r"[A-Za-z0-9_-]{1,40}")


def slot_path(project, name):
    """`save castle` keeps the save in the project's `.ley-saves` folder. A slot name is letters, digits, `-` and `_` only,
    so typing at the game can never write anywhere else. (A file path can be given with `--save` and `--load`.)"""
    if not SLOT_RE.fullmatch(name):
        raise LeyError("a save name is letters, digits, `-` and `_` (up to 40), for example `save castle`", 0)
    root = project if os.path.isdir(project) else os.path.dirname(project) or "."
    return os.path.join(root, ".ley-saves", name + ".leysave")


def list_slots(project):
    root = project if os.path.isdir(project) else os.path.dirname(project) or "."
    d = os.path.join(root, ".ley-saves")
    return sorted(f[:-8] for f in os.listdir(d) if f.endswith(".leysave")) if os.path.isdir(d) else []


def read_save(path_in):
    with open(path_in, encoding="utf-8") as f:
        data = json.load(f)
    if data.get("ley_save") != SAVE_FORMAT:
        raise LeyError(f"{path_in} is not a Ley save file this version understands", 0)
    return data


def interactive_with_save(project, seed):
    """Type a number to choose. Type `save FILE` to save at this exact moment, `quit` to stop."""
    def pick(texts, game):
        for i, t in enumerate(texts, 1):
            print(f"  {i}. {t}")
            if game.hints and game.hints[i - 1]:
                print(f"       {game.hints[i - 1]}")
        for t, why in game.locked:
            print(f"  (locked) {t}  [{why}]")
        while True:
            try:
                line = input("> ").strip()
            except EOFError:
                raise SystemExit(0)
            if line == "saves":
                slots = list_slots(project)
                print("  saves: " + (", ".join(slots) if slots else "(none yet; type `save NAME`)"))
                continue
            if line.startswith("save"):
                name = line[4:].strip() or "game"
                try:
                    target = slot_path(project, name)
                except LeyError as e:
                    print(f"  ({str(e).split(': ', 1)[-1]})")
                    continue
                os.makedirs(os.path.dirname(target) or ".", exist_ok=True)
                write_save(target, project, game, seed)
                print(f"  (saved to {target}; load it with `load {name}` or --load {target})")
                continue
            if line.startswith("load "):
                try:
                    target = slot_path(project, line[5:].strip())
                except LeyError as e:
                    print(f"  ({str(e).split(': ', 1)[-1]})")
                    continue
                if not os.path.exists(target):
                    print(f"  (there is no save called {line[5:].strip()}; `saves` lists them)")
                    continue
                data = read_save(target)
                raise ReloadSignal(list(data["choices"]), list(data.get("picks", [])), list(data.get("answers", [])), data["program"] != program_fingerprint(project))
            if line == "checkpoints":
                print("  checkpoints: " + (", ".join(c[0] for c in game.checkpoints) or "(none yet)"))
                continue
            if line == "back" or line.startswith("back "):
                if not game.cfg.allow_back:
                    print("  (this game does not allow going back)")
                    continue
                want = line[4:].strip()
                if want:
                    cp = [c for c in game.checkpoints if c[0] == want]
                    if not cp:
                        print(f"  (there is no checkpoint called {want}; `checkpoints` lists them)")
                        continue
                    keep, keep_a = cp[-1][1], cp[-1][2]
                else:
                    if not game.choice_log:
                        print("  (nothing to go back to yet)")
                        continue
                    keep = len(game.choice_log) - 1
                    keep_a = game.answer_marks[keep]
                raise ReloadSignal(game.choice_log[:keep], game.pick_log[:keep], game.answers_log[:keep_a])
            if line == "quit":
                raise SystemExit(0)
            if line in ("stats", "sheet", "inventory"):
                p = game.instances.get("player")
                print(stats_text(game, p) if p is not None else "  (this game has no player character)")
                continue
            try:
                k = int(line)
                if 1 <= k <= len(texts):
                    return k - 1
            except ValueError:
                pass
            print("  Please type one of the numbers (or `stats`, `back`, `save NAME`, `load NAME`, or `quit`).")
    return pick


def interactive(texts, game):
    return interactive_with_save(None, None)(texts, game)


def cmd_run(a):
    seed = a.seed
    replay, replay_answers, replay_picks, migrate = [], [], [], False
    if a.load:
        load_path = a.load if os.path.exists(a.load) or not SLOT_RE.fullmatch(a.load) else slot_path(a.project, a.load)
        data = read_save(load_path)
        if data["program"] != program_fingerprint(a.project) and not a.force_load:
            if "picks" not in data:
                raise LeyError("the game has changed since this save was made, so replaying it could go somewhere else. "
                               "Use --force-load to try anyway.", 0)
            migrate = True
        seed = data["seed"]
        replay = list(data["choices"])
        replay_picks = list(data.get("picks", []))
        replay_answers = list(data.get("answers", []))
        a.play = True
    live = interactive_with_save(a.project, seed) if a.play else None
    fixed = scripted([int(x) for x in a.choices.split(",")]) if a.choices else None
    base = live or fixed or (lambda t, g_: g_.rngs["player"].randrange(len(t)))
    state = {"left": list(replay), "picks": list(replay_picks), "n": len(replay), "migrate": migrate, "resume": False}
    renamed = {}

    def recap(g_):
        g_.echo = print
        start = max([i for i, l in enumerate(g_.out) if l.startswith("--- ")] or [0])
        print(f"[resumed at {g_.cfg.tick_name} {g_.tick_no}, after {state['n']} choices]")
        for l in g_.out[start:]:
            print(l)

    def chooser(texts, game):
        if state["left"]:
            k = state["left"].pop(0)
            want = state["picks"].pop(0) if state["picks"] else None
            if state["migrate"] and want is not None:
                want = game.cfg.renamed.get(want, want)
                if want in texts:
                    k = texts.index(want) + 1
                else:
                    print(f"[the game has changed: the option \"{want}\" is gone, so the replay stops here and you play on from this point]")
                    state["left"].clear()
                    state["picks"].clear()
                    state["n"] = len(game.choice_log)
                    state["resume"] = True
                    k = None
            if k is not None:
                state["resume"] = not state["left"]
                return min(max(k - 1, 0), len(texts) - 1)
        if state["resume"]:
            state["resume"] = False
            recap(game)
        return base(texts, game)

    ach_file = os.path.join(a.project, ".ley-achievements") if a.play and not a.load and not a.save and os.path.isdir(a.project) else None
    kept = []
    if ach_file and os.path.exists(ach_file):
        kept = [l.strip() for l in open(ach_file, encoding="utf-8") if l.strip()]
    while True:
        g = make_game(a.project, seed, chooser, echo=None if state["left"] else print)
        g.answer_queue = replay_answers + list(a.answer)
        g.live_ask = bool(a.play)
        g.unlocked = list(kept)
        try:
            g.run()
        except ReloadSignal as sig:
            print(f"\n[going back: replaying {len(sig.choices)} choices]\n")
            state.update(left=list(sig.choices), picks=list(sig.picks), n=len(sig.choices), migrate=sig.migrate, resume=False)
            replay = list(sig.choices)
            replay_answers = list(sig.answers)
            if not replay:
                state["resume"] = False
            continue
        finally:
            if a.save:
                write_save(a.save, a.project, g, seed)
                print(f"[save written to {a.save}]")
        if ach_file and g.unlocked:
            with open(ach_file, "w", encoding="utf-8") as f:
                f.write("\n".join(g.unlocked) + "\n")
        if not a.play or a.load:
            break
        if g.restart and not g.choice_log and not g.answers_log:
            print("\n[the game restarted before the player chose anything, so it stops here]")
            break
        if g.restart:
            print("\n[restarting]\n")
        else:
            try:
                again = input("\nPlay again? (y/n) ").strip().lower()
            except EOFError:
                again = "n"
            if again not in ("y", "yes"):
                break
        kept = list(g.unlocked)       # achievements survive a restart
        replay_answers = []
    if replay and g.echo is None:
        recap(g)
    print(f"\n[{g.stop}] ending: {g.ending}  ticks: {g.tick_no}  scenes: {g.scene_count}")
    for (code, msg), n in g.warnings.items():
        print(f"  {code}: {msg} (x{n})")
    if a.sheet:
        p = g.instances.get("player")
        print("\n" + (stats_text(g, p) if p is not None else "(this game has no player character; add `player Hero` to give it one)"))
    return 0


def one_run(args):
    path, seed = args
    try:
        g = make_game(path, seed)
        g.run()
        return {"seed": seed, "stop": g.stop, "ending": g.ending, "ticks": g.tick_no,
                "scenes": dict(g.visits), "warnings": [[c, m, n] for (c, m), n in g.warnings.items()],
                "achievements": list(g.unlocked)}
    except LeyError as e:
        return {"seed": seed, "stop": "error", "error": str(e), "ending": None, "ticks": 0,
                "scenes": {}, "warnings": [], "achievements": []}


def goal_check(kind, name, g):
    if kind == "ending":
        return g.ending == name
    if kind == "scene":
        return g.visits.get(name, 0) > 0
    return any(g.visits.get(sn, 0) > 0 and name in sc.tags for sn, sc in g.scenes.items())


def cmd_goal(a):
    """Search the player's choices for a way to reach a goal. Tries a few seeds; for each seed it
    explores choice paths one change at a time (breadth first) until the limit."""
    try:
        kind, name = a.goal.split(":", 1)
    except ValueError:
        print("a goal looks like ending:Thaw, scene:dragon_fight or tag:romance")
        return 2
    if kind not in ("ending", "scene", "tag"):
        print(f"unknown goal kind `{kind}`; use ending, scene or tag")
        return 2
    cfg, items = load_project(a.project)
    scenes = {i.name: i for i in items if type(i).__name__ == "SceneDecl"}
    if kind == "scene" and name not in scenes:
        print(f"no scene called `{name}`")
        return 2
    if kind == "tag" and not any(name in sc.tags for sc in scenes.values()):
        print(f"no scene has the tag \"{name}\"")
        return 2
    total, complete, errors = 0, 0, 0
    for k in range(a.seeds):
        seed = cfg.seed * 1000 + k
        queue, seen, exhausted = [[]], {()}, True
        while queue:
            if total >= a.limit:
                exhausted = False
                break
            prefix = queue.pop(0)
            sizes, taken = [], []

            def pick(texts, game, prefix=prefix, sizes=sizes, taken=taken):
                i = len(sizes)
                sizes.append(len(texts))
                # forced choices first; after that the seeded player decides, so every path is repeatable
                c = min(prefix[i], len(texts) - 1) if i < len(prefix) else game.rngs["player"].randrange(len(texts))
                taken.append(c)
                return c
            total += 1
            try:
                g = make_game(a.project, seed, pick)
                g.run()
            except LeyError:
                errors += 1
                continue
            if goal_check(kind, name, g):
                ch = ",".join(str(c + 1) for c in taken)
                print(f"FOUND after {total} playthroughs.")
                print(f"  seed {seed}, choices {ch or '(none needed)'}")
                print(f"  ending: {g.ending}   ticks: {g.tick_no}")
                print(f"  replay: ley run {a.project} --seed {seed}" + (f" --choices {ch}" if ch else ""))
                return 0
            for i in range(len(prefix), len(taken)):
                for alt in range(sizes[i]):
                    if alt != taken[i]:
                        nxt = tuple(taken[:i] + [alt])
                        if nxt not in seen:
                            seen.add(nxt)
                            queue.append(list(nxt))
        complete += 1 if exhausted else 0
        if not exhausted:
            break
    tried = min(a.seeds, complete + (0 if complete == a.seeds else 1))
    print(f"NOT FOUND in {total} playthroughs over {tried} seed(s).")
    if complete:
        print(f"  Every choice path was tried for {complete} seed(s); the goal is not reachable with those seeds.")
        print("  (Random events can differ with other seeds, so this is not a proof for every seed.)")
    else:
        print(f"  The search stopped at the limit of {a.limit}; raise it with --limit.")
    if errors:
        print(f"  {errors} playthroughs ended in an error and were skipped (run `ley test PROJECT` to see them).")
    return 1


def cmd_every_option(a):
    """Quicktest-style check: walk every choice path (breadth first, like --goal) and report hub options that were
    never available, plus any playthrough that ended in an error, with the choices that reproduce it."""
    cfg, _ = load_project(a.project)
    declared, offered, chosen = set(), set(), set()
    total, complete, errors, first_err = 0, 0, 0, None
    for k in range(a.seeds):
        seed = cfg.seed * 1000 + k
        queue, seen, exhausted = [[]], {()}, True
        while queue:
            if total >= a.limit:
                exhausted = False
                break
            prefix = queue.pop(0)
            sizes, taken = [], []

            def pick(texts, game, prefix=prefix, sizes=sizes, taken=taken):
                i = len(sizes)
                sizes.append(len(texts))
                c = min(prefix[i], len(texts) - 1) if i < len(prefix) else game.rngs["player"].randrange(len(texts))
                taken.append(c)
                return c
            total += 1
            g = make_game(a.project, seed, pick)
            g.hub_log = {"declared": declared, "offered": offered, "chosen": chosen}
            try:
                g.run()
            except LeyError as e:
                errors += 1
                if first_err is None:
                    first_err = (str(e), seed, ",".join(str(c + 1) for c in taken))
                continue
            for i in range(len(prefix), len(taken)):
                for alt in range(sizes[i]):
                    if alt != taken[i]:
                        nxt = tuple(taken[:i] + [alt])
                        if nxt not in seen:
                            seen.add(nxt)
                            queue.append(list(nxt))
        complete += 1 if exhausted else 0
        if not exhausted:
            break
    tried = min(a.seeds, complete + (0 if complete == a.seeds else 1))
    print(f"Every-option check: {total} playthroughs over {tried} seed(s).")
    print("  Every choice path was tried." if complete == tried else f"  Stopped at the limit of {a.limit}; raise it with --limit.")
    never = sorted(declared - offered)
    unchosen = sorted(offered - chosen)
    if never:
        print("\nOptions that were never available (their `if` or `needs` was never true when the hub came up):")
        for ln, label in never:
            print(f"  line {ln}: \"{label}\"")
    if unchosen:
        print("\nOptions that were available but never chosen (the search stopped early):")
        for ln, label in unchosen:
            print(f"  line {ln}: \"{label}\"")
    if not never and not unchosen:
        print(f"\nEvery option of the {len(declared)} option(s) in the hubs that came up was available and chosen at least once.")
    if first_err:
        print(f"\n{errors} playthroughs hit an error. First: {first_err[0]}")
        print(f"  replay: ley run {a.project} --seed {first_err[1]}" + (f" --choices {first_err[2]}" if first_err[2] else ""))
        return 1
    return 0


def cmd_test(a):
    if a.every_option:
        return cmd_every_option(a)
    if a.goal:
        return cmd_goal(a)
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
    if cfg.achievements:
        got = Counter(n for r in results for n in r["achievements"])
        print("\nAchievements (playthroughs that unlocked them):")
        for n in cfg.achievements:
            print(f"  {got.get(n, 0):5d}  {n}")
        missed = [n for n in cfg.achievements if not got.get(n)]
        if missed:
            print("\nNever unlocked:", ", ".join(missed))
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


def count_words(parts):
    """Words in a text. An interpolation counts as one word (with any characters stuck to it); every alternative of a
    `{a|b}` or `{if ...}` is counted, because a reader may see any of them."""
    from ley_proto import ast as A
    s, extra = "", 0
    for p in parts:
        if isinstance(p, A.Lit):
            s += p.s
        elif isinstance(p, A.Interp):
            s += "#"
        elif isinstance(p, A.CondText):
            extra += sum(count_words(b) for _, b in p.branches) + (count_words(p.otherwise) if p.otherwise else 0)
        elif isinstance(p, A.Variants):
            extra += sum(count_words(alt) for alt in p.alts)
    return len(s.split()) + extra


def scene_words(body):
    from ley_proto import ast as A
    from ley_proto.analysis import walk
    n = 0
    for s in walk(body):
        if isinstance(s, A.Narrate):
            n += count_words(s.text.parts)
        elif isinstance(s, A.Finish) and s.text is not None:
            n += count_words(s.text.parts)
        elif isinstance(s, A.Hub):
            for o in s.options:
                n += count_words(o.text.parts) + (count_words(o.hint.parts) if o.hint else 0)
    return n


def cmd_words(a):
    """How much is there to read? Counts narration, choices, hints and every variant alternative."""
    _, items = load_project(a.project)
    rows = [(i.name, scene_words(i.body)) for i in items if type(i).__name__ == "SceneDecl"]
    print(f"{sum(n for _, n in rows)} words the player can read, in {len(rows)} scenes.\n")
    for name, n in rows:
        print(f"  {n:6d}  {name}")
    return 0


def cmd_lint(a):
    """Problems a person can fix without running the game: names that are not defined anywhere (typos), calls to scenes
    and events that do not exist, and the scene-graph warnings. Each one has a file and a line, so an editor can underline it."""
    from ley_proto.analysis import undefined_names
    try:
        cfg, items = load_project(a.project)
    except LeyError as e:
        import re
        m = re.match(r"(?:line \d+: )?(setup/[^:]+): (.*)$", str(e))
        if not m:
            raise
        row = re.search(r"row (\d+)", m.group(2))
        problem = {"file": m.group(1), "line": int(row.group(1)) if row else 1, "code": "N003", "severity": "error", "message": m.group(2)}
        print(json.dumps({"problems": [problem]}, indent=2) if a.json else f"{problem['file']}:{problem['line']}: N003 {problem['message']}")
        return 1
    g = Game(cfg, items)
    found = [{"file": w["file"], "line": w["line"], "code": "N001" if w["message"].startswith("I don't") else "N002",
              "severity": "error", "message": w["message"]} for w in undefined_names(g, items)]
    for w in build_graph(g)["warnings"]:
        sc = g.scenes.get(w.get("scene"))
        found.append({"file": os.path.relpath(sc.file, a.project) if sc is not None and sc.file else "", "line": w["line"],
                      "code": w["code"], "severity": "warning", "message": w["message"]})
    found.sort(key=lambda w: (w["file"], w["line"], w["code"]))
    if a.json:
        print(json.dumps({"problems": found}, indent=2))
    elif not found:
        print("No problems found.")
    else:
        for w in found:
            print(f"{w['file']}:{w['line']}: {w['code']} {w['message']}")
    return 1 if any(w["severity"] == "error" for w in found) else 0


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


def cmd_format(a):
    from ley_proto.formatter import format_text, project_files
    changed = 0
    for fp in project_files(a.project):
        src = open(fp, encoding="utf-8").read()
        new = format_text(src)
        if new != src:
            changed += 1
            if a.check:
                print(f"would change {os.path.relpath(fp)}")
            else:
                with open(fp, "w", encoding="utf-8") as f:
                    f.write(new)
                print(f"formatted {os.path.relpath(fp)}")
    if not changed:
        print("already formatted")
    return 1 if (a.check and changed) else 0


def cmd_fix(a):
    from ley_proto.analysis import build_graph
    from ley_proto.formatter import fix_text, project_files
    from ley_proto.parser import parse_source
    total = 0
    for _round in range(5):                      # a fix can reveal another, so repeat until calm
        g = make_game(a.project)
        warns = build_graph(g)["warnings"]
        by_file = {}
        for w in warns:
            sc = g.scenes.get(w.get("scene"))
            if sc is not None and w["code"] in ("S001", "S003", "S004"):
                by_file.setdefault(sc.file, []).append(w)
        did = 0
        for fp, ws in by_file.items():
            src = open(fp, encoding="utf-8").read()
            new, fixed = fix_text(src, ws)
            if not fixed:
                continue
            parse_source(new, fp)                 # the fixed file must still parse, or nothing is written
            if a.check:
                for code, line in sorted(fixed):
                    print(f"{os.path.relpath(fp)} line {line}: {code} can be fixed")
            else:
                with open(fp, "w", encoding="utf-8") as f:
                    f.write(new)
                for code, line in sorted(fixed):
                    print(f"fixed {code} in {os.path.relpath(fp)} line {line}")
            did += len(fixed)
        total += did
        if not did or a.check:
            break
    left = [w for w in build_graph(make_game(a.project))["warnings"] if w["code"].startswith("S")]
    print(f"{total} fixed" if not a.check else f"{total} can be fixed", f"; {len(left)} suggestions need a person" if left else "")
    for w in left:
        print(f"  {w['code']} line {w['line']}: {w['message']}")
    return 1 if (a.check and total) else 0


def main():
    ap = argparse.ArgumentParser(prog="ley")
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("project")
    r.add_argument("--seed", type=int)
    r.add_argument("--choices")
    r.add_argument("--transcript", action="store_true", help="accepted for compatibility with the Rust tool; the text is the same")
    r.add_argument("--sheet", action="store_true", help="print the player's character sheet at the end")
    r.add_argument("--answer", action="append", default=[], help="a typed answer for `ask`; repeat for several")
    r.add_argument("--play", action="store_true")
    r.add_argument("--save", help="write a save file when the run ends (or when it stops with an error)")
    r.add_argument("--load", help="resume from a save file (continues interactively)")
    r.add_argument("--force-load", action="store_true")
    t = sub.add_parser("test")
    t.add_argument("project")
    t.add_argument("--runs", type=int, default=200)
    t.add_argument("--json")
    t.add_argument("--goal")
    t.add_argument("--seeds", type=int, default=5)
    t.add_argument("--limit", type=int, default=3000)
    t.add_argument("--every-option", action="store_true", help="try every choice path and report options that never come up")
    wd = sub.add_parser("words")
    wd.add_argument("project")
    gr = sub.add_parser("graph")
    gr.add_argument("project")
    gr.add_argument("--out")
    fm = sub.add_parser("format")
    fm.add_argument("project")
    fm.add_argument("--check", action="store_true")
    fx = sub.add_parser("fix")
    fx.add_argument("project")
    fx.add_argument("--check", action="store_true")
    sy = sub.add_parser("symbols", help="list every global variable with where it is used")
    sy.add_argument("project")
    sy.add_argument("--json", action="store_true")
    rn = sub.add_parser("rename", help="rename a global variable everywhere in the project")
    rn.add_argument("project")
    rn.add_argument("old")
    rn.add_argument("new")
    rn.add_argument("--dry-run", action="store_true", help="show what would change and change nothing")
    rn.add_argument("--json", action="store_true")
    li = sub.add_parser("lint", help="find typos and other problems without running the game")
    li.add_argument("project")
    li.add_argument("--json", action="store_true")
    br = sub.add_parser("build-rules", help="turn the tables in setup/ into game rules (writes generated/rules.ley)")
    br.add_argument("project")
    a = ap.parse_args()
    try:
        if a.cmd == "lint":
            return cmd_lint(a)
        if a.cmd == "build-rules":
            from ley_proto.setup import build_rules
            print(build_rules(a.project))
            return 0
        if a.cmd == "symbols":
            from ley_proto.refactor import run_symbols
            return run_symbols(a.project, a.json)
        if a.cmd == "rename":
            from ley_proto.refactor import run_rename
            return run_rename(a.project, a.old, a.new, a.dry_run, a.json)
        return {"run": cmd_run, "test": cmd_test, "graph": cmd_graph, "words": cmd_words, "format": cmd_format, "fix": cmd_fix}[a.cmd](a)
    except LeyError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
