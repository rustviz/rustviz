"""A claim about a borrow, decided by rustc's loans and regions alone.

The judge (`verdict.py`) reads the ways through a row one by one. Where the page
doesn't say which way it means, or a row has no step of its own, that gives no
answer. Three questions always have one:

  is there a borrow of this place on these rows (`lent`),
  can this variable have it: does it flow into the regions of its type, and is
  it there or still read (`has`),
  does it end on this row (`end_rows`).

"Yes" here means: on a way that passes these rows. "No": on none."""
import re
from . import fork, moves, until
from .claims import Name, names
from .mir import index_free, overlap, prefix, tup

FORMS = {"borrowed", "maybe", "also", "closure", "stays", "limit", "readonly", "points", "borrows", "oneof", "has", "it", "now", "lend", "from", "going", "ends", "ended", "stretches", "barred"}
SOME = "true of a way that passes here"


def around(J, body, n):
    """The points a gap can stand for: its own, those of the ways that cross it, and behind the steps of its row."""
    key = ("around", n)
    if key not in body._flow:
        out = set(J.p.all_points(body, n)[0])
        for p, r, a, q, s, *_ in J.p.pairs(body):
            if (r or (body.lo, body.lo))[1] <= n < s[0]: out |= {a or q, q}
        for b, i in until.on_line(body, n, True):
            st = body.steps(b)[i]
            if st["k"] in ("dead", "drop"): out.add((b, i))
            else: out |= {(b, i + 1)} if i + 1 < len(body.steps(b)) else {(m, 0) for m in body.edges(b)}
        body._flow[key] = out
    return body._flow[key]


def end_rows(J, body, l):
    """The rows this borrow ends on: of the last step it is there for, and of the
    last one before it that does something (scopes end behind that)."""
    key = ("end rows", l)
    if key not in body._flow:
        force, out, away = body.loans_before(), set(), J.p.exits(body)
        def rows(at):
            st = body.steps(at[0])[at[1]]
            return {st["s"][2], *[x for x, _ in away.get(at, ())]} if st["k"] in ("dead", "drop") else set(range(st["s"][0], st["s"][2] + 1)) if st["k"] == "call" and st["s"][2] - st["s"][0] < 9 else set(J.lines(body, at))
        last = [at for at, ls in force.items() if at[1] < len(body.steps(at[0])) and (l in ls or at in body.spots[l]) and at[0] in body.real
                and any(l not in force.get(q, ()) for q in ([(at[0], at[1] + 1)] if at[1] + 1 < len(body.steps(at[0])) else [(m, 0) for m in body.edges(at[0])]))]
        seen, todo = set(), last
        while todo:
            at = todo.pop()
            if at in seen: continue
            seen.add(at); out |= rows(at)
            if body.steps(at[0])[at[1]]["k"] in ("dead", "drop", "nop", "live", "goto", "fake"): todo += [(at[0], at[1] - 1)] if at[1] else [(b, len(body.steps(b)) - 1) for b in body.preds[at[0]] if b in body.real]
        # (`let Some(x) = &o else { … };`: x is there when the statement is over.)
        body._flow[key] = out | {n for lo, hi, n in body.lets if lo[0] in out}
    return body._flow[key]


def flows(body, l, v):
    return not body.flows(body.loans[l]["region"]).isdisjoint(body.locals[v]["regions"])


def has(J, body, l, ps, at):
    """One of these places has the borrow at one of these points, or its type keeps it there."""
    roots = {p[0] for p in ps}
    if not any(flows(body, l, v) for v in roots): return False
    mine = lambda h: any(prefix(index_free(p), h) or prefix(h, index_free(p)) for p in ps)
    return any(m == l and mine(h) for q in at for h, m in body.held().get(q, ())) or any(l in body.loans_before().get(q, ()) and any(v in roots for _, v in until.keepers(body, l, q)) for q in at)


def decide(J, A, loans_of, c, body, rows, lm):
    """The answer for these rows, or None. A = (Answer, OK, NO, OPEN)."""
    Answer, OK, NO, OPEN = A
    k, f = c.k, c.form
    if f not in FORMS or c.heads: return None
    yes, no = Answer(OK, SOME, "row"), lambda why, cause: Answer(NO, why, cause=cause)
    find = lambda x: J.p.find(body, x, rows[0])[0]
    at = set().union(*[around(J, body, n) for n in rows])
    if not at: return None
    # (`match &o { Some(s) => …`: beside the line from the head to the arm, s comes to be on the arm's row.)
    come = at | {q for b, i in until.on_line(body, rows[-1] + 1, True) for q in [(b, i), (b, i + 1)]} if lm else at
    force = body.loans_before()
    there = set().union(*[force.get(q, frozenset()) for q in at])
    made = {l for l in range(len(body.loans)) if any(J.spans(body, q, n) for q in body.spots[l] for n in rows)}
    told = lambda x: "" if len(rows) == 1 else f"-{rows[-1] + 1}"

    def lent(x, how=None, quiet=True):
        ps = find(x)
        return None if not ps else loans_of(body, ps, how, quiet=quiet)

    if f in ("borrowed", "maybe", "also", "closure", "stays", "limit", "readonly"):
        for x in names(k["x"]):
            mine = lent(x, k.get("how") or ("mutably" if f == "limit" else None), quiet=f not in ("limit", "readonly"))
            if mine is None: return None
            # (`v.push(match o { … })`: rustc has the mutable borrow, but until `push` runs it counts as a shared one.)
            if k.get("how") == "immutably": mine |= {l for l in lent(x) if J.reserved(body, l, at)}
            right = mine & (there | (made if lm is False else set()))
            if not right and f != "limit" and k.get("how") != "mutably" and not k.get("by") and loans_of(body, find(x), guard=True) & there: continue      # (a guard runs)
            if not right: return no(f"no {'mutable ' if k.get('how') == 'mutably' or f == 'limit' else 'immutable ' if k.get('how') else ''}borrow of {x} is in force on L{rows[0]}{told(x)}", "state") if mine or not J.p.beside_dead(body, rows[0]) else None
            if f in ("limit", "readonly"):
                # (A way that panics on this row has the borrow to its end: no row to name.)
                if k.get("during") == "Line" and not any(end_rows(J, body, l) for l in right): return None
                if k.get("during") == "Line" and not any(k["dl"] in end_rows(J, body, l) for l in right):
                    return no(f"this borrow of {x} ends on L{', L'.join(map(str, sorted(set().union(*[end_rows(J, body, l) for l in right]))))}, not on L{k['dl']}", "until")
                if k.get("during") == "Used":
                    for h in names(k["dby"]):
                        if len(names(k["x"])) > 1 and any(find(h) and has(J, body, l, find(h), at) for y in names(k["x"]) for l in lent(y, None) or ()): continue      # ("while health or bag is used": of hero.health and hero.bag, each has its own)
                        if find(h) and not any(has(J, body, l, find(h), at) for l in right): return no(f"{h} has no borrow of {x} here", "holder")
                continue
            for h in names(k.get("by") or ""):
                if re.match(r"the (for )?loop$|the match$|this call$|the caller$|it$", h): continue
                hs = find(h)
                if not hs: return None
                if len(names(k["x"])) > 1 and any(has(J, body, l, hs, come) for y in names(k["x"]) for l in lent(y, k.get("how")) or ()): continue
                if not any(has(J, body, l, hs, come) for l in right): return no(f"{h} has no borrow of {x} on L{rows[0]}{told(x)}", "holder")
        return yes
    if f in ("points", "borrows", "oneof", "has", "it", "now"):
        holder = k["h"] if f in ("has", "it", "now") else k["x"]
        hs = find(holder)
        if not hs: return None
        ofs, some = names(k["of"]), []
        for x in ofs:
            ps = find(x)
            if not ps: return None
            mine = loans_of(body, ps)
            deep = [q for q in ps if "*" in q[1]]
            got = any(has(J, body, l, hs, at | set(until.on_line(body, rows[0], True))) for l in mine)
            # (Handed on: `let mut at = head;`. The caller's borrow goes on in it.)
            got = got or any(not body.flows(r).isdisjoint(body.locals[h[0]]["regions"]) for q in deep for r in body.locals[q[0]]["regions"] for h in hs)
            some.append(got)
            if not got and not (getattr(k["of"], "one", False) or k.get("may")): return no(f"{holder} gets no borrow of {x}", "place") if mine or not deep else None
        return yes if any(some) else no(f"{holder} gets no borrow of {k['of']}", "place")
    if f in ("ends", "ended"):
        n = k.get("l") or rows[0]
        for x in names(k["x"]):
            mine = lent(x, k.get("how"))
            if not mine: return None
            hs = find(k["h"]) if isinstance(k.get("h"), Name) else None
            if hs: mine = {l for l in mine if any(flows(body, l, h[0]) for h in hs)}
            if not mine: return no(f"{k['h']} never has a borrow of {x}", "holder")
            if not any(n in end_rows(J, body, l) for l in mine): return no(f"no borrow of {x} ends on L{n}: it ends on L{', L'.join(map(str, sorted(set().union(*[end_rows(J, body, l) for l in mine]))[:6]))}", "until")
        return yes
    if f == "barred":
        lender, hs = find(k["lender"]), find(k["x"])
        if not lender or not hs: return None
        mine = {l for l in loans_of(body, lender, k["how"]) if any(flows(body, l, h[0]) for h in hs)}
        if not mine: return no(f"{k['x']} gets no {k['how'][:-2]} borrow of {k['lender']}", "holder")
        n = k.get("l") or rows[0]
        def conflict(st, l):
            of = body.loans[l]["of"]
            v = st.get("v") or {}
            hard = [tup(st["to"])] if st.get("to") else []
            hard += [tup(o[1]) for o in [*v.get("ops", ()), *st.get("ops", ())] if o[0] == "move"] + ([tup(v["p"])] if v.get("r") in ("ref", "raw") and v.get("kind") == "mut" else []) + ([tup(st["p"])] if st["k"] == "drop" else [])
            soft = until.places(st, False)
            return any(overlap(p, of) for p in hard + (soft if body.loans[l]["kind"] == "mut" else []))
        steps = [body.steps(b)[i] for b, i in until.on_line(body, n, True)]
        if any(conflict(st, l) for st in steps for l in mine): return yes
        return no(f"nothing on L{n} needs {k['lender']} against {k['x']}'s borrow", "act") if steps else None
    if f in ("lend", "from", "going"):
        for x in names(k["x"]):
            mine = lent(x, k["how"])
            if mine is None: return None
            if not mine & made and not (f == "from" and mine & there): return None
            if f == "lend" and (k.get("end") or k.get("keep")): return None
            if f == "going":
                hs = [h for y in names(k["by"]) for h in find(y)]
                if not hs: return None
                if not any(flows(body, l, h[0]) for l in mine & made for h in hs): return no(f"nothing of this borrow of {x} flows into {k['by']}", "holder")
        return yes
    return None
