"""Recheck the incoming edge of one arm without using product loan IDs.

Match the arm, the loan, and any named holder separately. A different
borrow of the same variable, even on the same row, does not witness this
claim. A surviving overlapping loan prevents an anonymous release.
"""

import copy, re
from collections import defaultdict
from evidence import Body, has, prefix
from calls import names

title = "loan on one arm"


def next_points(b, at):
    block = b.next_block[at[0]]
    return [t for t in b.after(at) if t[0] not in block.get("invalid", ())]


def path(b, first, last, avoid=()):
    pending = [first]
    seen = set(avoid)
    while pending:
        at = pending.pop()
        if at in seen:
            continue
        if at == last:
            return True
        seen.add(at)
        pending.extend(next_points(b, at))
    return False


def forks(b, at):
    block = b.next_block[at[0]]
    if not block.get("switch") or tuple(block["end"]) != at:
        return []
    return next_points(b, at)


def predecessor(b, target):
    if target[1] != 0:
        return
    preds = [
        tuple(j["end"])
        for j in b.next_block.values()
        if b.active(j["end"]) and target in next_points(b, tuple(j["end"]))
    ]
    if len(preds) == 1:
        return preds[0]


def last_pass(x, a, t):
    b = x.b
    if x.value["branch"] or path(b, t, a):
        return
    # Find the test itself. A false edge can separate the switch
    # and the actual end. One alternative returns to the test.
    at = a
    if not forks(b, at):
        at = predecessor(b, a)
        if not at or a[1] != 0:
            return
    succ = forks(b, at)
    if len(succ) < 2 or not any(path(b, q, at) for q in succ):
        return
    if path(b, t, at):
        return
    lo, hi = b.span(at)
    if not lo <= x.row <= hi:
        return
    if not b.site(at)["lowering"] or not any("ForLoop" in f for f in b.site(at)["lowering"]):
        return
    return dict(case="loop exit", test=at, span=[lo, hi])


def position(x, a, t):
    b = x.b
    if t not in next_points(b, a):
        return
    if x.when == "After the last pass":
        return last_pass(x, a, t)
    if predecessor(b, t) != a:
        return
    lo, hi = b.span(t)
    src = b.line(a)
    siblings = [q for q in forks(b, a) if q != t]
    code = b.code(t).strip()
    empty = bool(re.fullmatch(r"\{\s*\}", code))
    if not siblings:
        # At a match arm rustc emits a FalseEdge. The actual target
        # is the block after =>. Do not treat the imaginary alternative
        # as proof, or an if-let pattern on a test row as a whole arm.
        block = b.next_block[a[0]]
        if (
            x.when
            or x.value["branch"]
            or not empty
            or x.row != lo
            or len(block.get("checked_targets", [])) <= len(block["targets"])
        ):
            return
        start = b.site(t)["callsite"][0]
        if not b.src[:start].rstrip().endswith(b"=>"):
            return
        return dict(case="match arm", span=[lo, hi])
    if not x.value["branch"]:
        return
    if x.row != lo and not (empty and x.row == hi) and not (x.when and x.row == src):
        return
    cond = b.code(a).strip()
    if x.when:
        block = b.next_block[a[0]]
        subject = block.get("tested")
        if not subject or b.variable(subject)["ty"] != "bool":
            return
        targets = {int(k): v for k, v in block["switch"]}
        arms = {k: targets.get(k, block["otherwise"]) for k in (0, 1)}
        if arms[0] == arms[1]:
            return
        value = next((v for v, i in arms.items() if t[0] == i), None)
        if value is None:
            return
        expected = "When " + cond + " is " + ("true" if value else "false")
        if x.when != expected:
            return
        return dict(case="condition", tested=subject, text=cond, outcome=value)
    if src >= x.row or any(x.row in b.span(q) for q in siblings):
        return
    if b.site(t)["macros"] and not b.code(t).strip():
        return
    return dict(case="entry", span=[lo, hi], other=siblings)


def living(b, loan):
    """Reachable compiler points and transitions up to an actual end."""
    at = tuple(loan["at"])
    end = {
        (tuple(e["at"]), tuple(e["successor"]))
        for e in b.matching("LoanEnd", loan["place"])
        if not e.get("imaginary") and e["loan"] == loan["loan"]
    }
    before = set()
    live_edges = set()
    pending = [at]
    while pending:
        q = pending.pop()
        if q in before:
            continue
        before.add(q)
        for t in next_points(b, q):
            if (q, t) in end:
                continue
            live_edges.add((q, t))
            pending.append(t)
    return before, live_edges


def backed(b, loan, a, t):
    points, links = living(b, loan)
    if a not in points or (a, t) in links:
        return
    # Isolate just the ways that can lead to this release.
    prev = defaultdict(list)
    for u, v in links:
        prev[v].append(u)
    todo = [a]
    used = set()
    while todo:
        u = todo.pop()
        if u in used:
            continue
        used.add(u)
        todo.extend(prev[u])
    return used


def holder(b, loan, target, points):
    # Follow only a straight-line initialization of this holder, then
    # forbid an intervening replacement, move or scope exit on any way
    # to the disputed edge. A swapped pair is not a direct transfer.
    at = tuple(loan["at"])
    p = loan["store"]
    trace = [[at, p]]
    visited = {at}
    while target != p:
        after = [q for q in next_points(b, at) if q in points]
        if len(after) != 1 or after[0] in visited:
            return
        at = after[0]
        visited.add(at)
        here = b.by_point[at]
        uses = [
            e
            for e in here
            if e.get("place", {}).get("local") == p["local"]
            and e["k"]
            in (
                "Copy",
                "Move",
                "Borrow",
                "Reservation",
                "Assignment",
                "CallResult",
                "ScopeEnd",
                "DropSite",
            )
        ]
        if not uses:
            continue
        if len(uses) != 1:
            return
        u = uses[0]
        if u["k"] in ("Borrow", "Reservation") and u["place"] == dict(
            p, projection=p["projection"] + ["deref"]
        ):
            p = u["store"]
        elif u["k"] in ("Copy", "Move") and u["place"] == p:
            writes = [e for e in here if e["k"] in ("Assignment", "CallResult")]
            if len(writes) != 1:
                return
            w = writes[0]
            if w["op"] == "Call":
                if not w["type"].startswith("&"):
                    return
                if any(
                    e["k"] in ("Move", "Copy") and e != u and e.get("type", "").startswith("&")
                    for e in here
                ):
                    return
            elif w["op"] not in ("Aggregate", "Use") and not w.get("unsize_ref"):
                return
            p = w["place"]
        else:
            return
        if not p["local"] or p["projection"]:
            return
        trace.append([at, p])
    for q in points - visited:
        for e in b.by_point[q]:
            other = e.get("place")
            if not other or not (prefix(target, other) or prefix(other, target)):
                continue
            if e["k"] in ("Assignment", "CallResult", "ScopeEnd", "DropSite") and prefix(
                other, target
            ):
                return
            if e["k"] == "Move" and not e["copy_type"] and e["place"] == target:
                return
    return trace


def remaining(b, loan, a, t):
    p = loan["place"]
    for other in b.raw["loans"]:
        if loan == other:
            continue
        q = other["place"]
        if not (prefix(p, q) or prefix(q, p)):
            continue
        if (a, t) in living(b, other)[1]:
            return True
    return False


def prove(x):
    if (
        x.tag != "BorrowEnds"
        or x.group != "release of a loan"
        or x.why not in ("how", "paths", "until", "kept", "place", "condition")
    ):
        return
    b = x.b
    v = x.value
    if len(v["of"]) != 1:
        return
    who = v["of"][0]
    p = who.get("place")
    last = v.get("last")
    if not p or not names(b, who):
        return
    if last and not names(b, last):
        return

    def column(ep):
        return has(ep, b.id, p) or has(ep, b.id, dict(p, projection=[]))

    if x.arrow():
        if not x.ids() or not column(x.end):
            return
        if last and not has(x.start, b.id, last["place"]):
            return
    elif not column(x.start) and not (last and has(x.start, b.id, last["place"])):
        return
    matches = []
    for e in b.matching("LoanEnd", p):
        if e.get("imaginary") or not b.active(e["successor"]):
            continue
        a = tuple(e["at"])
        t = tuple(e["successor"])
        where = position(x, a, t)
        if not where:
            continue
        loan = next(
            (l for l in b.raw["loans"] if l["loan"] == e["loan"] and l["place"] == p), None
        )
        if not loan or not b.active(loan["at"]):
            continue
        if loan["kind"] != "Shared" and not loan["kind"].startswith("Mut"):
            continue
        mode = "Shared" if loan["kind"] == "Shared" else "Mutable"
        if v["how"] != mode:
            continue
        points = backed(b, loan, a, t)
        if not points:
            continue
        if remaining(b, loan, a, t):
            continue
        trace = None
        target = last["place"] if last else None
        if x.arrow() and not last:
            c = x.start.get("Column")
            if not c or len(c["places"]) != 1 or c["body"] != b.id:
                continue
            target = c["places"][0]
            if not names(b, dict(place=target, text=c["label"])):
                continue
        if target:
            trace = holder(b, loan, target, points)
            if not trace:
                continue
        matches.append(dict(body=b.id, loan=loan, edge=[a, t], arm=where, holder=trace))
    if len(matches) == 1:
        return matches[0]


def plant(x, proof):
    yield "wrong row", x.shift()
    yield "different loan mode", x.with_value(
        how="Mutable" if x.value["how"] == "Shared" else "Shared"
    )
    wrong = dict(text="wrong variable", place=dict(local=0, projection=[]))
    yield "wrong lender", x.with_value(of=[wrong])
    yield "wrong holder", x.with_value(last=wrong)
    yield "wrong branch status", x.with_value(branch=not x.value["branch"])
    if x.arrow():
        yield "reverse arrow", x.change(start=x.end, end=x.start)
    if proof["arm"]["case"] == "condition":
        s = x.when.rsplit(" ", 1)[0]
        yield "opposite outcome", x.change(
            when=s + (" false" if x.when.endswith(" true") else " true")
        )
    elif proof["arm"]["case"] == "loop exit":
        yield "another iteration", x.change(when="On each pass")
    else:
        yield "absent test", x.change(when="When absent_predicate is true")
    b = x.b
    a, t = proof["edge"]

    def change_end(edit):
        events = [
            (
                edit(e)
                if e["k"] == "LoanEnd"
                and tuple(e["at"]) == a
                and tuple(e["successor"]) == t
                and e["loan"] == proof["loan"]["loan"]
                else e
            )
            for e in b.events
        ]
        return x.change(b=Body(dict(b.raw, events=events), b.src))

    yield "imaginary end", change_end(lambda e: dict(e, imaginary=True))
    others = [q for q in forks(b, a) if q != t]
    if others:
        yield "end only on sibling", change_end(lambda e: dict(e, successor=list(others[0])))
    loan = proof["loan"]
    extra = dict(loan, loan=max(i["loan"] for i in b.raw["loans"]) + 1)
    surviving = Body(dict(b.raw, loans=b.raw["loans"] + [extra]), b.src)
    yield "overlapping loan survives", x.change(b=surviving)
