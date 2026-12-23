"""Where ways part, meet and end, what they pass by, and what comes next.

  meet, part, over   "The paths meet here", "The paths part here", "The program
                     never gets past this line"
  skips              "This path skips L4 to L6"
  next               "When c is true, t moves out on L19"
  barred             "r needs the immutable borrow of v, and L5 changes v, so you
                     can't use r any more"
  tested, guardreads what a line looks at

A way is one of rustc's own graph (`Program.pairs`: each step with a line of its
own, and the next one). A "no" is only given if no way of the program fits."""
import re
from . import fork, moves, until
from .mir import index_free, overlap, prefix, tup

DOES = {"Moves": "moves out", "Dropped": "is dropped", "Gets": "gets a new value", "Borrowed": "is borrowed", "BorrowedMut": "is borrowed mutably", "Read": "is read"}


def tell(J, A, c, body, line): return globals()["_" + c.form](J, A, c, body, line)


def covers(r, n): return r is not None and r[0] <= n <= r[1]


def _nobody(J, A, c, body, line): return A[0](A[3], "no reason is given that rustc's code could show")
_loopover = _nobody


def _meet(J, A, c, body, line):
    """Two different steps lead to the same next one, across this line."""
    Answer, OK, NO, OPEN = A
    by = {}
    for p, r, a, q, s, *_ in J.p.pairs(body):
        # (`let r = if … { … } else { … };`: r gets its value where the statement ends.)
        at = body.steps(q[0])[q[1]]["s"]
        k = max([k for lo, hi, k in body.lets if tuple(lo) <= (at[0], at[1]) and (at[2], at[3]) <= tuple(hi)], default=0)
        by.setdefault(q, {})[p] = (r, (max(s[0], k), max(s[1], k)))
    for q, ps in by.items():
        if len(ps) > 1 and any(covers(s, line) or r and r[0] <= line <= s[0] or r and s[0] <= line <= r[1] for r, s in ps.values()): return Answer(OK)
    # (`r = loop { if c { break a; } else { break b; } };`: rustc brings the ways out together above the loop's last row.)
    for x in fork.tests(J.p.src) + J.p.src.labeled():
        if x.kind not in ("loop", "label") or not x.body or J.p.src.clean.count("\n", 0, x.body[1] - 1) + 1 != line: continue
        within = lambda at: x.at <= J.p.off(body, at) < x.body[1]
        rounds = {b for b, m in body.back if within((m, 0)) or within((b, 0))}
        if any(len(ps) > 1 and within(q) and all(p and within(p) for p in ps) and not rounds & {b for b, _ in until.after(body, [q])} for q, ps in by.items()): return Answer(OK)
    return Answer(OPEN, "a scope's end stands between") if line in body.loose else Answer(NO, f"no two ways of the program meet around L{line}", cause="act")


def _part(J, A, c, body, line):
    Answer, OK, NO, OPEN = A
    by = {}
    for p, r, a, q, s, *_ in J.p.pairs(body): by.setdefault(p, {})[q] = (r, s)
    for p, qs in by.items():
        if len(qs) > 1 and any(covers(r, line) or r and min(r[0], s[0]) <= line <= max(r[1], s[0]) for r, s in qs.values()): return Answer(OK)
    return Answer(OPEN, "a scope's end stands between") if line in body.loose else Answer(NO, f"no two ways of the program part around L{line}", cause="act")


def _over(J, A, c, body, line):
    Answer, OK, NO, OPEN = A
    on, on_from = set(), {}
    for p, r, a, q, s, *_ in J.p.pairs(body):
        if covers(s, line): on.add(q)
        if covers(r, line): on_from.setdefault(p, set()).add(not covers(s, line))
    if not on: return Answer(OPEN, "no step of its own on this line")
    if any(p not in on_from for p in on) or not any(any(x) for x in on_from.values()): return Answer(OK)
    return Answer(NO, f"every way over L{line} goes on", cause="act")


def _skips(J, A, c, body, line):
    """A way comes from above these rows and gets behind them, or leaves, without a step on them."""
    Answer, OK, NO, OPEN = A
    a, b = c.k["a"], c.k["b"]
    # (A lane from row to row skips only what stands between them.)
    lo, hi = c.k.get("rows") or (a, b)
    if a < lo or b > hi or a == b == hi > lo: return Answer(NO, f"this line runs from L{lo} to L{hi}", cause="place")
    on = lambda r: r is not None and a <= r[0] and r[1] <= b
    pairs = J.p.pairs(body)
    if not any(on(s) for p, r, _, q, s, *_ in pairs): return Answer(OPEN, "no step on these rows in rustc's code")
    # (Told of a way that is on this line, or comes to it: what lies above, it can't pass by.)
    top = c.k.get("top") or line
    # (The head of the loop this way leaves is on it: what it skips begins behind.)
    def past(r, q):
        r = (r[0], r[0]) if r in J.p.fors else r
        # (`}`: what the head made ends there for rustc, also on the way that never came in.)
        over = b > a and r[0] == r[1] == b and body.steps(q[0])[q[1]]["k"] in ("dead", "drop", "goto") and re.match(r"\s*\}", J.p.src.rows[b - 1])
        return on(r) and not r[0] == r[1] == a == top and not over
    if b < top and not any(m in body.real and J.p.off(body, (m, 0)) <= J.p.src.offset(a) for _, m in body.back): return Answer(NO, f"L{a}" + (f" to L{b}" if b > a else "") + f" lies above L{top}, where this way begins", cause="place")
    # Every way from the start to the end, or round a loop, that has no step there.
    by, first, last = {}, [], [p for p, *_ in pairs if p and not body.edges(p[0])]
    for x in pairs: by.setdefault(x[0], []).append(x)
    seen, todo, free = set(), [None], False
    while todo:
        p = todo.pop()
        if p in seen: continue
        seen.add(p)
        if p is not None and not by.get(p): free = True
        for x in by.get(p, ()):
            if past(x[4], x[3]): continue
            if x[6] or not body.edges(x[3][0]) or not by.get(x[3]): free = True
            todo.append(x[3])
    if not free: return Answer(NO, f"every way of the program comes to L{a}" + (f" to L{b}" if b > a else ""), cause="act")
    if any((r is None or r[0] < a or r[0] > b) and not on(s) and (s[0] > b or again or (r and r[0] > b)) for p, r, _, q, s, away, again in pairs): return Answer(OK)
    if any(not body.edges(q[0]) and q[1] == len(body.steps(q[0])) - 1 and not on(s) for p, r, _, q, s, *_ in pairs): return Answer(OK)
    return Answer(NO, f"every way of the program comes to L{a}" + (f" to L{b}" if b > a else ""), cause="act")


def does(J, body, ps, st):
    """What a step does to one of these places: words of `DOES`."""
    out = set()
    for m, p in moves.operands(st):
        if not any(overlap(p, q) for q in ps): continue
        if m == "move": out |= {"Moves", "Dropped"} if st["k"] == "call" and moves.tail(st["f"]) == "drop" else {"Moves"}
        if m == "mut": out |= {"BorrowedMut", "Borrowed"}
        if m == "shared": out |= {"Borrowed", "Read"}
        if m in ("copy", "fake"): out.add("Read")
        # (A `&mut` handed on is lent, not given away.)
        if m == "mut" and "*" in p[1]: out |= {"Moves", "Read"}
        if m == "move" and body.locals[p[0]]["ref"]: out |= {"Borrowed", "BorrowedMut", "Read"}
        if m in ("copy", "shared") and body.locals[p[0]]["ref"]: out.add("Borrowed")
    if st["k"] == "fake": out.add("Read") if any(overlap(tup(st["p"]), q) for q in ps) else None
    if st["k"] == "drop" and any(overlap(tup(st["p"]), q) for q in ps): out.add("Dropped")
    if st.get("to") and any(overlap(tup(st["to"]), q) for q in ps): out.add("Gets")
    return out


def _next(J, A, c, body, line):
    Answer, OK, NO, OPEN = A
    x, l, want = c.k["x"], c.k.get("l"), c.k["does"]
    ps, why = J.p.find(body, x, line)
    if not ps: return Answer(OPEN, why)
    # (Right behind what this row does; "After the loop, …": told of a way further on.)
    go = J.p.onward(body, line)
    if body.view is not None: go = sorted({p for p in go if body.tags[p] in body.view} | fork.first_seen(body, [p for p in go if body.tags[p] in (None, "T")]))
    at = go or J.p.points(body, line)[0] or J.p.onward(body, line) or J.p.all_points(body, line)[0]
    if not at: return Answer(OPEN, "no way passes here")
    rows = [l] if l else range(body.lo, body.hi + 1)
    # (In a loop the way with this condition may come to it on a later pass, with another outcome.)
    on = {q for n in rows for q, st in moves.steps(body, n, every=True) if want in does(J, body, ps, st)}
    # (`continue`: the way leaves here, and rustc itself says "dropped here" at the brace.)
    if want == "Dropped" and l: on |= {(b, i) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] == "drop" and st["s"][2] == l and body.sees((b, i)) and want in does(J, body, ps, st)}
    if not on:
        if J.moves.elsewhere(body, x, l or line) or any(J.p.src.closure_at(n) for n in rows): return Answer(OPEN, "inside a closure")
        return Answer(NO, f"{x} {DOES[want].replace('is ', 'isn’t ', 1) if want not in ('Moves', 'Gets') else {'Moves': 'doesn’t move', 'Gets': 'gets no new value'}[want]}" + (f" on L{l}" if l else ""), cause="act")
    if l is None and any(q in on for q, _ in moves.steps(body, line, False)): return Answer(OK)
    ways = until.after(body, at)
    if not on & ways and (l in (None, line) or any(a[0] <= line < k == l for a, _, k in body.lets)):
        # ("s is dropped", told of this very row)
        at = sorted(until.entering(J.p, body, line)) or at
        ways = until.after(body, at)
        if body.view is not None: ways = {q for q in ways if body.tags[q] in body.view}
    if not on & ways: return Answer(NO, f"no way from here comes to L{l}" if l else f"no way from here where {x} {DOES[want]}", cause="paths")
    if c.k.get("sure"):
        # Every way on from here has it, or goes round for ever.
        seen, todo = set(), list(at)
        while todo:
            q = todo.pop()
            if q in seen or q in on: continue
            seen.add(q)
            steps = body.steps(q[0])
            if q[1] < len(steps):
                if body.view is not None and body.tags[q] not in body.view: continue      # (not a way with this condition)
                if steps[q[1]]["k"] == "return" or steps[q[1]]["k"] in ("dead", "live") and any(steps[q[1]]["l"] == p[0] for p in ps):
                    return Answer(NO, f"on some of the ways from here only" + (f": not every one comes to L{l}" if l else ""), cause="paths")
                todo.append((q[0], q[1] + 1))
            else: todo += [(m, 0) for m in body.edges(q[0])]
    return Answer(OK)


def _barred(J, A, c, body, line):
    """rustc itself: a use of x behind the line is refused, for what that line does."""
    Answer, OK, NO, OPEN = A
    x, l = c.k["x"], c.k.get("l") or line
    lane = c.k.get("lane") or c.k.get("rows")
    if lane and lane[0] <= line:
        # (Beside the other arm's rows: a use put there would stand on another way.)
        arm = next((b for b in J.p.src.around(line) if b[2] in ("block", "match", "closure")), None)
        if arm and not (arm[0] <= J.p.src.starts[lane[0] - 1] < arm[1] or arm[0] < (lambda o: o + len(J.p.src.clean[o:]) - len(J.p.src.clean[o:].lstrip()))(J.p.src.starts[lane[1] - 1]) < arm[1]): return Answer(OPEN, "beside rows of another way")
        # (`if c { break 'a s; }` on its first row: the lane is that of the way that leaves.)
        if lane[0] == line and lane[1] > line + 1 and re.search(r"\{[^{}]*\b(return|break|continue)\b[^{}]*\}", J.p.src.clean[J.p.src.offset(line):J.p.src.starts[line] if line < len(J.p.src.starts) else None]): return Answer(OPEN, "beside rows of another way")
    # ("the mutable borrow of s", which x has only immutably.)
    if c.k.get("how") and c.k.get("lender"):
        from .verdict import loans_of
        ps, to = J.p.find(body, c.k["lender"], line)[0] or [], {r for p in J.p.find(body, x, line)[0] or [] for r in body.locals[p[0]]["regions"]}
        has = lambda how: any(not body.flows(body.loans[n]["region"]).isdisjoint(to) for n in loans_of(body, ps, how))
        if has(None) and not has(c.k["how"]): return Answer(NO, f"{x} has no borrow of {c.k['lender']} that is made {c.k['how']}", cause="how")
    text = J.spelled(body, x, line)
    if not text: return Answer(OPEN, "no use of it fits here")
    got = J.asked_all((line, f"let _ = &{text};"))
    if got is None: return Answer(OPEN, "no use of it fits here")
    here, rest = got
    if not here and not rest and l == line and not lane:
        # (`if c { break 'a s; }`, `} else {`: s goes with the way that leaves; the use rustc was asked about stands on the other.)
        gone = [((b, i), (st["l"], ()) if st["k"] == "dead" else tup(st["p"])) for b, i in until.on_line(body, line, True) for st in [body.steps(b)[i]] if st["k"] in ("dead", "drop") and any((st["l"] if st["k"] == "dead" else st["p"][0]) == q[0] for q in J.p.find(body, c.k["lender"], line)[0] or [])]
        gone += [((b, i), tup(p)) for (b, i), st in moves.steps(body, line) for m, p in moves.operands(st) if m == "move" and any(overlap(tup(p), q) for q in J.p.find(body, c.k["lender"], line)[0] or [])]
        ls = {n for n, ln in enumerate(body.loans) for at, p in gone if overlap(ln["of"], p)}
        hs = {p[0] for p in J.p.find(body, x, line)[0] or []}
        on = until.after(body, [(b, i + 1) for (b, i), _ in gone], False)
        if ls and not on & set(J.p.points(body, line)[0]) and any(not body.flows(body.loans[n]["region"]).isdisjoint(body.locals[h]["regions"]) for n in ls for h in hs): return Answer(OK)
        if gone and not on & set(J.p.points(body, line)[0]): return Answer(OPEN, "told of the way that leaves here")
    if not here and not rest: return Answer(NO, f"rustc accepts `let _ = &{text};` behind L{line}", "asked", "state")
    if not rest: return Answer(OPEN, f"rustc refuses it for another reason ({', '.join(here)})")
    bad = _bars(J, A, c, body, line, l)
    if bad: return bad
    if any(r == l for _, r in rest): return Answer(OK, "", "asked")
    # (E0597, "borrowed value does not live long enough", stands where it is borrowed: does it go on L7?)
    lent = {ln["of"][0] for ln in body.loans for e, r in rest if e in ("E0597", "E0716") for b, i in body.spots[body.loans.index(ln)] if body.steps(b)[i]["s"][0] <= r <= body.steps(b)[i]["s"][2]}
    if any(st["k"] in ("dead", "drop") and (st["l"] if st["k"] == "dead" else st["p"][0]) in lent for b, i in until.on_line(body, l, True) for st in [body.steps(b)[i]]): return Answer(OK, "", "asked")
    # (`let Some(x) = o else {⏎ … };`: told where it ends.)
    if any(lo[0] <= r <= hi[0] and l in (n, hi[0]) for lo, hi, n in body.lets for _, r in rest): return Answer(OK, "", "asked")
    # (A longer statement: told where it begins or ends.)
    if any(st["s"][0] <= l <= st["s"][2] and st["s"][0] <= r <= st["s"][2] for _, r in rest for b in body.real for st in body.steps(b) if st["k"] == "call" or st["k"] == "assign" and st["v"]["r"] in ("agg", "ref")): return Answer(OK, "", "asked")
    return Answer(NO, f"rustc refuses it for what L{rest[0][1]} does", "asked", "place")


def _bars(J, A, c, body, line, l):
    """"x needs the immutable borrow of v, and L5 changes v": the kind of the borrow, and what L5 does."""
    Answer, OK, NO, OPEN = A
    lender, want, how = c.k.get("lender"), c.k.get("does"), c.k.get("how")
    ps = lender and J.p.find(body, lender, l)[0]
    if not ps: return None
    kinds = {x["kind"] for x in body.loans if not x.get("quiet") and any(overlap(index_free(tup(x["of"])), index_free(p)) for p in ps)}
    if how and kinds and ("mut" if how == "mutably" else "shared") not in kinds: return Answer(NO, f"{lender} is never borrowed {how}", cause="how")
    got = set().union(*[does(J, body, ps, st) for _, st in moves.steps(body, l, every=True)], set())
    drops = {"Dropped"} if any(st["k"] in ("drop", "dead") and l in (st["s"][0], st["s"][2]) and any(p[0] == (st["p"][0] if st["k"] == "drop" else st["l"]) for p in ps) for b in body.real for st in body.steps(b)) else set()
    if not got and not drops: return None
    if want in DOES and want not in got | drops and (want == "Gets" and got or not J.moves.elsewhere(body, lender, l)): return Answer(NO, f"L{l} doesn't do that to {lender}", cause="act")
    return None


def _tested(J, A, c, body, line):
    Answer, OK, NO, OPEN = A
    src, x = J.p.src, c.k["x"]
    row = lambda o: src.clean.count("\n", 0, o) + 1
    root = re.search(r"[A-Za-z_]\w*", x)
    seen = False
    for t in fork.tests(src):
        ops = t.ops if t.kind == "match" else [o for o in t.ops if o[2] or t.kind == "for"]
        ops = ops + [(a[2][0], a[2][1], "", src.text[a[2][0]:a[2][1]]) for a in t.arms if a[2] and re.search(r"\blet\b", src.clean[a[2][0]:a[2][1]])]
        for o in ops:
            if not (row(o[0]) <= line <= row(o[1]) or row(t.at) <= line <= row(o[1])): continue
            seen = True
            if root and re.search(rf"\b{root[0]}\b", o[3]): return Answer(OK)
    if not seen: return Answer(NO, f"L{line} tests no pattern", cause="act") if not re.search(r"\bmatches!|\bassert", src.rows[line - 1]) else Answer(OPEN, "a macro's test")
    return Answer(OPEN, f"what is tested here isn't {x} by name")


def _guardreads(J, A, c, body, line):
    Answer, OK, NO, OPEN = A
    src = J.p.src
    row = lambda o: src.clean.count("\n", 0, o) + 1
    name = re.search(r"[A-Za-z_]\w*", c.k["x"])[0]
    seen = False
    for t in fork.tests(src):
        for a in t.arms:
            if not a[2] or not row(a[0]) <= line <= row(a[2][1]): continue
            seen = True
            # ("can read": whether it does is not said.)
            if re.search(rf"\b{name}\b", a[1]): return Answer(OK)
    return Answer(NO, f"no guard on L{line} has a {name} of its own pattern", cause="act")
