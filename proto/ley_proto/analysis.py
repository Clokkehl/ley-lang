"""Static analysis: the scene graph (PROGRAM-MODEL.md section 7) and simple warnings."""
import difflib

from . import ast as A


def walk(stmts):
    """Yield every statement, descending into blocks."""
    for s in stmts:
        yield s
        if isinstance(s, A.If):
            yield from walk(s.body)
            yield from walk(s.orelse)
        elif isinstance(s, (A.ForEach, A.Repeat, A.While, A.After)):
            yield from walk(s.body)
        elif isinstance(s, A.Match):
            for _, b in s.arms:
                yield from walk(b)
            yield from walk(s.orelse)
        elif isinstance(s, A.Hub):
            for o in s.options:
                yield from walk(o.body)
        elif isinstance(s, A.FirstTime):
            yield from walk(s.body)
            yield from walk(s.orelse)


def exprs_in(node):
    """Yield every expression node under `node` (expression or text)."""
    stack = [node]
    while stack:
        n = stack.pop()
        if n is None:
            continue
        yield n
        if isinstance(n, A.Text):
            for p in n.parts:
                if isinstance(p, A.Interp):
                    stack.append(p.expr)
                elif isinstance(p, A.CondText):
                    for c, ps in p.branches:
                        stack.append(c)
                        stack.append(A.Text(ps, 0))
                    if p.otherwise:
                        stack.append(A.Text(p.otherwise, 0))
                elif isinstance(p, A.Variants):
                    for alt in p.alts:
                        stack.append(A.Text(alt, 0))
        elif isinstance(n, (A.Bin, A.Compare, A.BoolOp)):
            stack += [n.l, n.r]
        elif isinstance(n, A.Unary):
            stack.append(n.x)
        elif isinstance(n, A.Range):
            stack += [n.lo, n.hi]
        elif isinstance(n, A.Ternary):
            stack += [n.cond, n.a, n.b]
        elif isinstance(n, A.Coalesce):
            stack += [n.l, n.r]
        elif isinstance(n, A.Query):
            stack += [n.src, n.where, n.by]
        elif isinstance(n, A.ListComp):
            stack += [n.expr, n.src, n.where]
        elif isinstance(n, A.Attr):
            stack.append(n.obj)
        elif isinstance(n, A.Index):
            stack += [n.obj] + n.args
        elif isinstance(n, A.Slice):
            stack += [n.obj, n.lo, n.hi]
        elif isinstance(n, A.Call):
            stack.append(n.fn)
            stack += [a for _, a in n.args]
        elif isinstance(n, (A.ListLit, A.TupleLit, A.SetLit)):
            stack += n.items
        elif isinstance(n, A.MapLit):
            for k, v in n.pairs:
                stack += [k, v]


def stmt_exprs(s):
    """The expressions a single statement itself reads (not those in nested blocks)."""
    if isinstance(s, A.Narrate):
        return [s.text]
    if isinstance(s, A.Assign):
        out = [s.value]
        for t in s.targets:
            if isinstance(t, A.Attr):
                out.append(t.obj)
            elif isinstance(t, A.Index):
                out += [t.obj] + t.args
        if s.op != "=":
            out += s.targets
        if s.until is not None:
            out.append(s.until)
        return out
    if isinstance(s, (A.CallScene, A.Fire, A.Force)):
        return [a for _, a in s.args]
    if isinstance(s, A.If):
        return [s.cond]
    if isinstance(s, A.ForEach):
        return [s.iter] + ([s.where] if s.where is not None else [])
    if isinstance(s, A.Repeat):
        return [s.count]
    if isinstance(s, A.While):
        return [s.cond]
    if isinstance(s, A.GainItem):
        return [s.subject, s.item]
    if isinstance(s, A.Todo):
        return [s.text]
    if isinstance(s, A.Match):
        return [s.subject]
    if isinstance(s, A.Hub):
        return ([o.text for o in s.options] + [o.guard for o in s.options if o.guard] + [o.needs for o in s.options if o.needs]
                + [e for o in s.options if o.each for e in (o.each[1], o.each[2]) if e is not None])
    if isinstance(s, A.Finish):
        return [s.text] if s.text else []
    if isinstance(s, A.Return):
        return [s.value] if s.value else []
    if isinstance(s, A.ExprStmt):
        return [s.expr]
    return []


def read_keys(nodes, locals_=()):
    """Keys a set of expressions reads: a global name, or `.field` for an attribute."""
    keys = set()
    for root in nodes:
        for n in exprs_in(root):
            if isinstance(n, A.Name) and n.id not in locals_:
                keys.add(n.id)
            elif isinstance(n, A.Attr):
                keys.add("." + n.name)
    return keys


def write_keys(stmts, locals_=()):
    keys = set()
    for s in walk(stmts):
        if isinstance(s, A.GainItem):
            t = s.subject
            if isinstance(t, A.Name) and t.id not in locals_:
                keys.add(t.id)
            elif isinstance(t, A.Attr):
                keys.add("." + t.name)
        if isinstance(s, A.Assign) and not s.let:
            for t in s.targets:
                while isinstance(t, A.Index):
                    t = t.obj
                if isinstance(t, A.Name) and t.id not in locals_:
                    keys.add(t.id)
                elif isinstance(t, A.Attr):
                    keys.add("." + t.name)
    return keys


def ends_cleanly(body):
    """True if the scene body visibly ends with a hub, continue, return, finish or force."""
    for s in walk(body):
        if isinstance(s, A.Hub) and s.loop:
            return True
        if isinstance(s, (A.Continue, A.Return, A.Finish, A.Force)):
            return True
    return False


def build_graph(game):
    g = game
    nodes, edges, warnings = [], [], []

    def edge(a, b, kind, **extra):
        edges.append({"from": a, "to": b, "kind": kind, **extra})

    handlers = {}
    for p, _, tr, _, name in g.rules:
        if tr.kind == "on":
            handlers.setdefault(tr.event, []).append(f"rule:{name}")

    sim_writes = {}
    for p, _, tr, _, name in g.rules:
        loc = {tr.each_var} if tr.each_var else set()
        loc |= set(tr.event_params)
        sim_writes.setdefault(f"rule:{name}", set()).update(write_keys(tr.body, loc))
        nodes.append({"id": f"rule:{name}", "kind": "rule", "name": name, "priority": p})
    for tname, info in g.types.items():
        if info["kind"] == "entity":
            for tr in info["triggers"]:
                key = f"type:{tname}"
                sim_writes.setdefault(key, set()).update(write_keys(tr.body, set()) | write_keys(tr.body))
    all_sim_written = set().union(*sim_writes.values()) if sim_writes else set()

    scene_writes, scene_reads, when_reads = {}, {}, {}
    called = set()
    for name in g.scene_order:
        sc = g.scenes[name]
        params = {p.name for p in sc.params}
        body = list(walk(sc.body))
        w = write_keys(sc.body, params)
        r = set()
        for s in body:
            r |= read_keys(stmt_exprs(s), params)
        scene_writes[name], scene_reads[name] = w, r
        cond = sc.when if sc.when is not None else sc.whenever
        when_reads[name] = read_keys([cond], params) if cond is not None else set()
        node = {"id": f"scene:{name}", "kind": "scene", "name": name, "file": sc.file, "line": sc.line,
                "priority": sc.priority, "once": sc.once,
                "call_only": sc.when is None and sc.whenever is None and sc.on_event is None and not sc.sequence,
                "trigger": "whenever" if sc.whenever is not None else ("event:" + sc.on_event if sc.on_event else None),
                "has_hub": any(isinstance(s, A.Hub) and s.loop for s in body),
                "ends_game": any(isinstance(s, A.Finish) for s in body)}
        nodes.append(node)
        for s in body:
            if isinstance(s, A.CallScene):
                called.add(s.name)
                edge(f"scene:{name}", f"scene:{s.name}", "call", certainty="definite" if s in sc.body else "possible")
            elif isinstance(s, A.Force):
                called.add(s.name)
                edge(f"scene:{name}", f"scene:{s.name}", "force", certainty="possible")
            elif isinstance(s, A.Fire):
                for h in handlers.get(s.name, []):
                    edge(f"scene:{name}", h, "fire", event=s.name)
                for other in g.scene_order:
                    if g.scenes[other].on_event == s.name:
                        edge(f"scene:{name}", f"scene:{other}", "fire", event=s.name)
        for key in sorted(w):
            edge(f"scene:{name}", f"var:{key}", "writes")
        for key in sorted(r):
            edge(f"var:{key}", f"scene:{name}", "reads") if key in all_written_names(g) else None
        if not ends_cleanly(sc.body) and sc.when is not None and not sc.sequence:
            warnings.append({"code": "F007", "scene": name, "line": sc.line,
                             "message": f"scene `{name}` has no hub, `continue`, `return` or `finish_game`; it would be treated as `continue`"})

        warnings.extend(lint_scene(g, name, sc))      # every scene, not just the last one

    for rname, keys in sim_writes.items():
        for key in sorted(keys):
            edge(rname, f"var:{key}", "writes")

    # unlock edges: A writes something that B's `when` reads
    time_keys = {"tick", "elapsed"}
    for b in g.scene_order:
        reads = when_reads[b]
        for a in g.scene_order:
            if a == b:
                continue
            hit = (scene_writes[a] & reads) - time_keys
            if hit:
                edge(f"scene:{a}", f"scene:{b}", "unlock", via=sorted(hit))
        for rn, keys in sim_writes.items():
            hit = (keys & reads) - time_keys
            if hit:
                edge(rn, f"scene:{b}", "unlock", via=sorted(hit))

    # warnings
    for name in g.scene_order:
        sc = g.scenes[name]
        if sc.when is None and sc.whenever is None and sc.on_event is None and not sc.sequence and name not in called:
            warnings.append({"code": "F001", "scene": name, "line": sc.line,
                             "message": f"scene `{name}` has no `when` and nothing calls it, so it can never play"})
        if sc.when is not None:
            reads = when_reads[name] - time_keys
            never = {k for k in reads if k in g.globals and not _written_anywhere(k, scene_writes, sim_writes)
                     and k not in ("tick",)}
            if never and len(never) == len(reads) and "tick" not in when_reads[name]:
                static = _static_value(g, sc)
                if static is False:
                    warnings.append({"code": "F002", "scene": name, "line": sc.line,
                                     "message": f"`when` of `{name}` is false at the start and nothing ever changes {sorted(never)}"})
    return {"nodes": nodes, "edges": edges, "warnings": warnings}


def all_written_names(g):
    return set(g.globals)


def _written_anywhere(key, scene_writes, sim_writes):
    return any(key in w for w in scene_writes.values()) or any(key in w for w in sim_writes.values())


def _static_value(g, sc):
    from .interp import Frame
    try:
        return bool(g.eval(sc.when, Frame()))
    except Exception:
        return None


# ---------------------------------------------------------------- suggestions and small lints
def _plus_one(st):
    return (isinstance(st, A.Assign) and st.op == "+=" and len(st.targets) == 1
            and isinstance(st.value, A.Num) and st.value.v == 1)


def _same_target(a, b):
    def key(ts):
        if len(ts) != 1:
            return None
        t = ts[0]
        if isinstance(t, A.Name):
            return ("n", t.id)
        if isinstance(t, A.Attr) and isinstance(t.obj, A.Name):
            return ("a", t.obj.id, t.name)
        return None
    ka = key(a)
    return ka is not None and ka == key(b)


def lint_scene(g, name, sc):
    """Suggestions: S001 loop-with-if -> where, S002 counting loop -> count, S003 if/else assign -> `a if c else b`,
    S004 `if not` with no else -> unless, S005 hard-coded a/an before an inserted value, S006 repeated narration patterns -> `grammar`. T020 unknown tag in scenes()."""
    out = []
    known_tags = {t for s_ in g.scenes.values() for t in s_.tags}

    def warn(code, line, msg):
        out.append({"code": code, "scene": name, "line": line, "message": msg})

    for st in walk(sc.body):
        if isinstance(st, A.Narrate):
            for p, nxt in zip(st.text.parts, st.text.parts[1:]):
                if isinstance(p, A.Lit) and isinstance(nxt, A.Interp) and p.s.endswith(" "):
                    w = p.s.rstrip(" ").split(" ")[-1]
                    if w.lower() in ("a", "an"):
                        warn("S005", st.text.line or sc.line, f"this text writes \"{w}\" in front of a {{...}} value, but the right one depends on "
                             f"the word that gets inserted. Write `{{article(...)}}` instead, which picks a or an for you")
        counting = False
        if isinstance(st, A.ForEach) and len(st.body) == 1:
            inner_body = st.body[0].body if isinstance(st.body[0], A.If) and not st.body[0].orelse else st.body
            if len(inner_body) == 1 and _plus_one(inner_body[0]):
                counting = True
                warn("S002", getattr(st, "line", 0) or sc.line, "this loop only counts. You can write it as `count(n in ... where ...)` "
                                      "and drop the loop")
        if not counting and isinstance(st, A.ForEach) and st.where is None and len(st.body) == 1 and isinstance(st.body[0], A.If):
            inner = st.body[0]
            if not inner.orelse:
                var = ", ".join(st.names)
                warn("S001", getattr(st, "line", 0) or sc.line, f"this loop only does something when a condition is true. You can write it as "
                                      f"`for each {var} in ... where <condition>` and drop the `if`")
        if isinstance(st, A.If) and not st.unless and not st.orelse and isinstance(st.cond, A.Unary) and st.cond.op == "not":
            warn("S004", getattr(st, "line", 0) or sc.line, "`if not ...` reads better as `unless ...`")
        if (isinstance(st, A.If) and len(st.body) == 1 and len(st.orelse) == 1
                and isinstance(st.body[0], A.Assign) and isinstance(st.orelse[0], A.Assign)
                and st.body[0].op == "=" and st.orelse[0].op == "="
                and _same_target(st.body[0].targets, st.orelse[0].targets)):
            warn("S003", getattr(st, "line", 0) or sc.line, "both branches set the same thing. You can write it on one line: "
                                  "`x = <a> if <condition> else <b>`")
    openings = {}
    for st in walk(sc.body):
        if not isinstance(st, A.Narrate):
            continue
        parts = st.text.parts
        ln = st.text.line or sc.line
        n_var = sum(1 for p in parts if isinstance(p, A.Variants))
        if n_var >= 3:
            warn("S006", ln, f"this text has {n_var} {{a|b}} choices. Writing it as a `grammar` keeps the alternatives in one place, "
                 f"and a grammar never gives the same pick twice in a row")
        flat = "".join(p.s if isinstance(p, A.Lit) else "#" if isinstance(p, A.Interp) else "" for p in parts).lower().split()
        if len(flat) >= 4:
            key = " ".join(flat[:3])
            if key not in openings:
                openings[key] = [ln, 0]
            openings[key][1] += 1
    for key, (ln, n) in openings.items():
        if n >= 3:
            warn("S006", ln, f"{n} lines in this scene start with \"{key} ...\". If they are variations on one idea, "
                 f"write it once as a `grammar` and let the game pick")
    for st in walk(sc.body):
        for root in stmt_exprs(st):
            for n in exprs_in(root):
                if isinstance(n, A.Call) and isinstance(n.fn, A.Name) and n.fn.id == "scenes" and n.args:
                    a0 = n.args[0][1]
                    if isinstance(a0, A.Text) and all(isinstance(p, A.Lit) for p in a0.parts):
                        tag = "".join(p.s for p in a0.parts)
                        if tag not in known_tags:
                            close = difflib.get_close_matches(tag, sorted(known_tags), n=1)
                            tip = f" Did you mean \"{close[0]}\"?" if close else ""
                            warn("T020", getattr(st, "line", 0) or sc.line, f"no scene has the tag \"{tag}\".{tip}")
    return out


# ---------------------------------------------------------------- undefined names (N001)
_BINDER_FIELDS = ("names", "var", "each_var", "event_params", "label")


def _nodes(obj):
    """Every dataclass node under `obj`, depth first."""
    stack = [obj]
    while stack:
        n = stack.pop()
        if isinstance(n, (list, tuple)):
            stack.extend(n)
        elif hasattr(n, "__dataclass_fields__"):
            yield n
            stack.extend(getattr(n, f) for f in n.__dataclass_fields__)


def undefined_names(g, items):
    """A name that is read or assigned somewhere but is not defined anywhere in the project: a global, a constant, an
    instance, a scene, a function, a built-in, the clock, a field (rules and methods read their own fields bare), or a
    name bound anywhere (`let`, `for each`, a parameter, a comprehension). That is deliberately generous, so a hit is a
    typo and never a scoping opinion. Returns [{file, line, name, message}]. Library code is not reported."""
    from .interp import BUILTINS
    known = (set(g.globals) | set(g.enum_vals) | set(g.instances) | set(g.grammars) | set(g.relations) | set(g.types)
             | set(g.scenes) | set(g.events) | set(g.rule_names) | set(g.fns) | set(BUILTINS) | set(g.traits)
             | {g.cfg.tick_name, "tick", "knows"})      # every entity has a `knows` set built in
    bound = set()
    for node in (n for it in items for n in _nodes(it)):
        for f in _BINDER_FIELDS:
            v = getattr(node, f, None)
            if isinstance(v, str):
                bound.add(v)
            elif isinstance(v, (list, tuple)):
                bound.update(x for x in v if isinstance(x, str))
        if isinstance(node, (A.Param, A.FieldDecl, A.GrammarRule)):
            bound.add(node.name)        # (a grammar's rules refer to each other by name inside their text)
        if isinstance(node, A.ModifierDecl):
            bound.update(c[1] for c in node.clauses if isinstance(c[1], str))
        if isinstance(node, A.HubOption) and node.each:
            bound.update(x for x in node.each[0] if isinstance(x, str))
        if isinstance(node, A.Assign) and node.let:
            for t in node.targets:
                bound.update(x.id for x in _nodes(t) if isinstance(x, A.Name))
    known |= bound
    out, seen = [], set()
    for it in items:
        src = getattr(it, "_src", None)
        if src is None:
            continue
        for node in _nodes(it):
            if isinstance(node, A.Assign) and node.let:
                continue
            if isinstance(node, (A.CallScene, A.Force, A.Fire)):
                pool = g.events if isinstance(node, A.Fire) else g.scenes
                kind = "event" if isinstance(node, A.Fire) else "scene"
                if node.name not in pool and (src, node.line, node.name) not in seen:
                    seen.add((src, node.line, node.name))
                    out.append({"file": src, "line": node.line, "name": node.name,
                                "message": f"there is no {kind} called `{node.name}`; " + g._hint(node.name, sorted(pool))})
            if isinstance(node, A.Name) and node.id not in known and (src, node.line, node.id) not in seen:
                seen.add((src, node.line, node.id))
                out.append({"file": src, "line": node.line, "name": node.id,
                            "message": f"I don't know the name `{node.id}`; " + g._hint(node.id, sorted(known))})
    return out
