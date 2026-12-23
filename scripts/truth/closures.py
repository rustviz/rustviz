"""What a closure takes with it, and what its body does to that.

A closure is made by one step of rustc's code, which lists what goes into it: a
value, or a borrow made for it. Its body is a function of its own (its name is
written in that step), where the n-th capture is the field n of its first
argument. Both are read; the source isn't."""
import re
from . import fork, moves
from .mir import overlap, prefix, tup


def made(J, body):
    """Every closure this function makes: [(point, step, [(place, "move" or how)])]."""
    if "closures" not in body._flow:
        out = []
        for b in sorted(body.real):
            for i, st in enumerate(body.steps(b)):
                v = st.get("v") or {}
                if v.get("r") != "agg" or v["what"] != "closure": continue
                takes = []
                for o in v["ops"]:
                    if o[0] == "const": takes.append((None, "")); continue
                    p = tup(o[1])
                    if body.shown(p): takes.append((p, "move")); continue
                    refs = [(tup(s["v"]["p"]), s["v"]["kind"]) for n in body.real for s in body.steps(n) if s["k"] == "assign" and tup(s["to"]) == p and s["v"]["r"] == "ref"]
                    src = [tup(q[1]) for n in body.real for s in body.steps(n) if s["k"] == "assign" and tup(s["to"]) == p and s["v"]["r"] in ("use", "cast") for q in s["v"]["ops"] if q[0] != "const"]
                    takes.append(refs[0] if refs else (src[0], "move") if src else (None, ""))
                out.append(((b, i), st, takes))
        body._flow["closures"] = out
    return body._flow["closures"]


def held(J, body, at):
    """The variables this closure goes into."""
    return [d[1] for d in moves.onward(body, tup(body.steps(at[0])[at[1]]["to"]), at) if d[0] == "var"] if not body.shown(tup(body.steps(at[0])[at[1]]["to"])) else [tup(body.steps(at[0])[at[1]]["to"])]


def caller(J, A, c, line):
    """"The closure's caller", or the function the closure is written for."""
    Answer, OK, NO, OPEN = A
    mine = [b for b in J.p.bodies_at(line) if b.name in J.p.nested]
    if not mine: return Answer(NO, f"no closure runs on L{line}: the function's caller is meant", cause="scope")
    f = c.k.get("f")
    if not f: return Answer(OK)
    seen = set()
    for b in J.p.bodies:
        for at, st, _ in made(J, b):
            if st["v"].get("def") in {m.name for m in mine}: seen |= {moves.tail(d[1]) for d in moves.follow(b, at) if d[0] == "call"}
    if not seen: return Answer(OPEN, "where the closure goes isn't clear")
    return Answer(OK) if moves.tail(f) in seen else Answer(NO, f"the closure goes into {', '.join(sorted(seen))}, not into {f}", cause="dest")


def tell(J, A, c, body, line):
    Answer, OK, NO, OPEN = A
    if c.form == "caller": return caller(J, A, c, line)
    here = [m for m in made(J, body) if m[1]["s"][0] <= line <= m[1]["s"][2]]
    if not here:
        # (The name was found inside the closure: the function that makes it is around it.)
        for b in sorted(J.p.bodies, key=lambda b: b.hi - b.lo):
            if b is not body and any(m[1]["s"][0] <= line <= m[1]["s"][2] for m in made(J, b)): return tell(J, A, c, b, line)
    if c.kind == "holder": c = type(c)("closure", "borrows", c.sentence, (), x=c.k["x"], how=c.k["how"])      # ("The closure borrows s immutably", beside its body)
    if c.form == "does": return _does(J, A, c, body, line, here)
    if not here: return Answer(OPEN, "rustc's code makes no closure on this line")
    if c.form == "made": return Answer(OK)
    x = c.k["x"]
    ps, why = J.p.find(body, x, line)
    if not ps: return Answer(OPEN, why)
    if c.k.get("h"):
        hs = J.p.find(body, c.k["h"], line)[0] or []
        here = [m for m in here if any(prefix(h, v) or prefix(v, h) for h in hs for v in held(J, body, m[0]))] or here
    got = {how for _, _, takes in here for p, how in takes if p and any(overlap(p, q) for q in ps)}
    if not got and x.startswith("*") and any(p and p[0] == q[0] for _, _, takes in (here if c.form != "does" else ms) for p, _ in takes for q in ps): return Answer(OPEN, f"the closure takes the reference that leads to {x}")
    if not got: return Answer(NO, f"the closure takes nothing of {x}", cause="act")
    want = {"owns"} if c.form == "owns" else {c.k["how"]}
    said = {{"move": "owns", "shared": "immutably", "mut": "mutably"}.get(g, g) for g in got}
    if want & said: return Answer(OK)
    return Answer(NO, f"the closure {'owns' if 'owns' in said else 'borrows'} {x}{'' if 'owns' in said else ' ' + sorted(said)[0]}", cause="mode")


def _does(J, A, c, body, line, here):
    Answer, OK, NO, OPEN = A
    k, x = c.k, c.k["x"]
    if k["runs"] == "ThisCall": h = c.k["mark"][0]
    else: h = k.get("h")
    ps, why = J.p.find(body, x, line)
    if not ps and k["runs"] == "ThisCall":      # (declared further down, or gone here: the closure still has it)
        ps = [q for n, q, *_ in body.names if n == re.sub(r"[₀-₉].*| from L.*|\..*", "", x)]
    if not ps: return Answer(OPEN, why)
    ms = here if k["runs"] != "ThisCall" else made(J, body)
    if h:
        hs = J.p.find(body, h, line)[0] or []
        ms = [m for m in ms if any(prefix(y, v) or prefix(v, y) for y in hs for v in held(J, body, m[0]))] or (ms if k["runs"] != "ThisCall" else [])
    if not ms: return Answer(OPEN, "which closure is meant isn't clear")
    got = []
    for _, st, takes in ms:
        inner = next((b for b in J.p.bodies if b.name == st["v"].get("def")), None)
        if inner is None: got.append(Answer(OPEN, "the closure's body isn't in rustc's dump")); continue
        for i, (p, how) in enumerate(takes):
            qs = [q for q in ps if p and overlap(p, q)]
            if qs: got.append(_body(J, A, c, inner, i, how != "move", [q[1][len(p[1]):] for q in qs]))
    if not got and x.startswith("*") and any(p and p[0] == q[0] for _, _, takes in (here if c.form != "does" else ms) for p, _ in takes for q in ps): return Answer(OPEN, f"the closure takes the reference that leads to {x}")
    if not got: return Answer(NO, f"the closure takes nothing of {x}", cause="act")
    return next((a for a in got if a.v == OK), next((a for a in got if a.v == OPEN), got[0]))


def _body(J, A, c, b, n, by_ref, parts):
    """The body b: what it does to these parts of its n-th capture."""
    Answer, OK, NO, OPEN = A
    k, x = c.k, c.k["x"]
    def mine(p):
        if p[0] != 1: return False
        s = p[1][1:] if p[1][:1] == ("*",) else p[1]
        if s[:1] != (f".{n}",): return not s
        s = s[1:]
        if by_ref: s = s[1:] if s[:1] == ("*",) else None
        return s is not None and any(overlap((0, s), (0, q)) for q in parts)
    acts = {}
    def put(a, at): acts.setdefault(a, set()).add(at)
    for blk in b.real:
        for i, st in enumerate(b.steps(blk)):
            at = (blk, i)
            for m, p in moves.operands(st):
                if not mine(p): continue
                if m == "move": put("Returns" if any(d[0] in ("caller", "built") for d in moves.follow(b, at)) else "Moves", at); put("Moves", at)
                elif m == "mut": put("CanChange", at)
                elif m == "shared": put("Borrows", at); put("OnlyReads", at)
                elif m in ("copy", "fake"): put("OnlyReads", at)
            if st.get("to") and mine(tup(st["to"])) and len(st["to"][1]): put("Changes", at)
            if st["k"] == "drop" and mine(tup(st["p"])): put("Drops", at)
    # (`*r += 1` of a `&mut` it owns, `n += f(&mut n)`: both are changes.)
    want = k["does"]
    for a in ("Changes", "CanChange"):
        if a == "Changes" and want == a and a not in acts and "CanChange" in acts: return Answer(OPEN, f"the closure lends {x} mutably")
    if want == "OnlyReads":
        bad = [a for a in ("Changes", "CanChange", "Moves") if a in acts]
        if bad: return Answer(NO, f"the closure's body {'moves' if bad == ['Moves'] else 'changes'} {x}", cause="act")
    # (What a body that runs once took and didn't use ends with it.)
    if want not in acts:
        if want == "Drops": return Answer(OPEN, "rustc's code of the closure has no drop step for it")
        return Answer(NO, f"the closure's body never {dict(Changes='changes', CanChange='lends', OnlyReads='reads', Borrows='borrows', Returns='returns', Moves='moves')[want]} {x}" + (" mutably" if want == "CanChange" else ""), cause="act")
    on = acts[want] | (acts.get("CanChange", set()) if want == "Changes" else set())
    if not k.get("sure"): return Answer(OK)
    view = b
    if k.get("when"):
        ws = fork.ways(J.p, b, k["when"][0], b.lo)
        if len(k["when"]) > 1 or not ws: return Answer(OPEN, f"the closure has no such test: {', '.join(k['when'])}")
        view = fork.view(fork.unfold(J.p, b, ws[0]), ws[0].with_)
        on = {(m, i) for m in range(len(view.blocks)) for i in range(len(view.steps(m))) if (view.orig[m], i) in on}
        if not any(view.sees(q) for q in on): return Answer(NO, f"with this condition the closure doesn't do that to {x}", cause="condition")
    seen, todo = set(), [(0, 0)]
    while todo:
        q = todo.pop()
        if q in seen or q in on or not view.sees(q): continue
        seen.add(q)
        if q[1] < len(view.steps(q[0])):
            if view.steps(q[0])[q[1]]["k"] == "return": return Answer(NO, f"not on every run: a way through the closure's body leaves {x} alone", cause="paths")
            todo.append((q[0], q[1] + 1))
        else: todo += [(m, 0) for m in view.edges(q[0])]
    return Answer(OK)
