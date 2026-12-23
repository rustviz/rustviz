"""Who keeps this loan alive at this point, and until when.

The borrow checker's own answer. A loan is in force while a variable that is
still read later has a type with a region the loan may flow into: such a
variable keeps it (`keepers`), whether or not its present value is that
reference. Where the loan ends is rustc's own table (`loan_ends`).

  ends    "H isn't used after this, so the borrow of X ends here."
  lasts   "… until H's last use on L9", "… for as long as H uses it"

Causes, besides those of `verdict`:
  kept    the borrow doesn't end there: something else keeps it, or H itself
  until   the borrow ends elsewhere, or by another variable's last use
  never   told to end by a new value, but it was never used with this one
"""
import collections
import re
from .claims import names
from .mir import overlap, prefix, tup


JUMP = "the way to this line has just lost it"


def keepers(body, loan, at):
    """Variables that keep the loan alive here: {(name or None, local)}."""
    rs = body.flows(body.loans[loan]["region"])
    read = body.live_before(True, False).get(at, ())
    return {(body.shown((v, ())), v) for v in body.live_before(True).get(at, ()) if not rs.isdisjoint(body.locals[v]["regions"]) and (v in read or minds(body, loan, v))}


def minds(body, loan, v):
    """Dropping v needs the borrow. (Dropping a `Vec<&T>` doesn't look at what
    its references point to: rustc lets the borrow end before.)"""
    key = ("minds", loan, v)
    if key not in body._flow:
        rs = body.flows(body.loans[loan]["region"])
        dropped = any(st["k"] == "drop" and st["p"][0] == v for b in body.counted for st in body.steps(b))
        body._flow[key] = not dropped or any(l == v and x in rs for l, x in body.d.get("drops", ()))
    return body._flow[key]


def made_before(body, l, at):
    """The point lies behind the borrow, on the very same way of the line."""
    return any(at[0] == b and at[1] > i and body.steps(b)[i]["s"][0] == body.steps(b)[min(at[1], len(body.steps(b)) - 1)]["s"][0] for b, i in body.spots[l])


def cut(body, ls, own, line):
    """`let old = &mut *r; r = next;`: a new value for r, while the borrow of *r is in force."""
    force = body.loans_before()
    return any(body.steps(b)[i]["k"] == "assign" and tup(body.steps(b)[i]["to"]) in own and any(l in force.get((b, i), ()) and l not in force.get((b, i + 1), ()) for l in ls) for b, i in on_line(body, line) if i < len(body.steps(b)))


def leaves(J, body, ls, line):
    """`break;`: what this way drops, and with it these borrows, it drops on this row."""
    from .loans import end_rows
    return bool(re.search(r"\b(break|continue|return)\b", J.p.src.clean.split("\n")[line - 1])) and all(line in end_rows(J, body, l) for l in ls)


def told(ks): return ", ".join(sorted({n or "a hidden value" for n, _ in ks})) or "the caller"


def on_line(body, n, every=False):
    """Points on line n: before and after each of its steps."""
    if "on_line" not in body._flow:
        by, ended = collections.defaultdict(set), body.prog.exits(body)
        for b in body.real:
            for i, st in enumerate(body.steps(b)):
                if st["k"] in ("dead", "drop"):
                    for l in {l for l, _ in ended.get((b, i), ())} or {st["s"][2]}: by[l].add((b, i))
                    continue
                r = body.row(st)
                for l in range(r[0], r[1] + 1) if r else (): by[l].add((b, i))
        body._flow["on_line"] = dict(by)
    return {at for at in body._flow["on_line"].get(n, ()) if every or body.sees(at)}


def entering(prog, body, n, strict=False):
    """Points where a path comes to line n, and those just before the gap.
    `strict`: not the last step of the line before."""
    out = set()
    behind = set(prog.points(body, n)[0])
    for p, r, a, q, s, *_ in prog.pairs(body):
        if s[0] <= n <= s[1] and not (r and r[0] <= n <= r[1]): out.add(q)
        if p and (a in behind or q in behind): out.add(a if strict and a and r[1] < n else p)
    # (On the way into a pass: the loop's head, where the pass isn't begun yet.)
    return {x for x in out if body.sees(x) or body.view is not None and body.way.count and body.tags[x] in ("T", "U") and body.view <= {"F", "L"}}


def coming(prog, body, n):
    """The first steps of line n, on ways the view shows or that lead into them."""
    come = {q: s for p, r, a, q, s, *_ in prog.pairs(body) if s[0] <= n <= s[1] and not (r and r[0] <= n <= r[1])}
    come = {q for q, s in come.items() if s == (n, n)} or set(come)      # (not the head of the `for` around it)
    if body.view is None: return come
    # ("When c is true, …" at the row of the test itself: from the test on.)
    from . import fork
    return {q for q in come if body.tags[q] in body.view} or fork.first_seen(body, come)


def read_on(body, local, n):
    """The variable is read or borrowed on line n."""
    for b in body.real:
        for st in body.steps(b):
            s = st["fs"] if st["k"] == "call" else st["s"]
            if st["k"] not in ("dead", "live") and s[0] <= n <= s[2] and local in body._uses(st)[0]: return True
    # (`r.push(⏎ r.len()⏎ );`: what a call takes, it uses where the call ends.)
    calls = [bl["t"] for b, bl in enumerate(body.blocks) if b in body.real and bl["t"]["k"] == "call" and bl["t"]["s"][0] < n == bl["t"]["s"][2] and not bl["t"]["s"][4]]
    given = {o[1][0] for t in calls for o in t["ops"] if o[0] != "const"}
    return local in given or any(st["k"] == "assign" and st["to"][0] in given and local in body._uses(st)[0] for b in body.real for st in body.steps(b))


def places(st, mention=True):
    """Places this step reads, borrows or writes into."""
    v = st.get("v") or {}
    out = [o[1] for o in list(v.get("ops", ())) + list(st.get("ops", ())) + [st[f] for f in ("on", "fop") if st.get(f)] if o[0] != "const"]
    if v.get("p"): out.append(v["p"])
    if mention and st["k"] == "fake" and st.get("why") == "mention": out.append(st["p"])
    if st.get("to") and "*" in st["to"][1]: out.append(st["to"])
    return [tup(p) for p in out]


def used_again(body, p, starts, value, but=None, mention=True):
    """The line where place p is read again from here (`but`: not on this one);
    `value`: before it gets a new one."""
    seen, todo = set(), list(starts)
    while todo:
        at = todo.pop()
        if at in seen: continue
        seen.add(at)
        b, i = at
        steps = body.steps(b)
        if i >= len(steps): todo += [(m, 0) for m in body.edges(b)]; continue
        st = steps[i]
        if any(overlap(q, p) for q in places(st, mention)) and (st["fs"] if st["k"] == "call" else st["s"])[0] != but: return (st["fs"] if st["k"] == "call" else st["s"])[0]
        if st["k"] in ("dead", "live") and st["l"] == p[0]: continue
        if value and st.get("to") and prefix(tup(st["to"]), p): continue
        todo.append((b, i + 1))
    return None


def written_on(body, ps, n):
    """The place, or what holds it, gets a value on line n, and not its first."""
    for b in body.real:
        for i, st in enumerate(body.steps(b)):
            s = st["s"]
            if st.get("to") and (s[0] <= n <= s[2] or any(k == n and a <= (s[0], s[1]) and (s[2], s[3]) <= z for a, z, k in body.lets)) and any(prefix(tup(st["to"]), p) or prefix(p, tup(st["to"])) and "*" not in st["to"][1][len(p[1]):] for p in ps) and any(s[0] != "none" for p in ps for s in body.status(p).get((b, i), ())): return True
    return False


def after(body, starts, round=True):
    """Every point a program can reach from these, in steps (round: also on the next pass of a loop)."""
    seen, todo = set(), list(starts)
    while todo:
        at = todo.pop()
        if at in seen: continue
        seen.add(at)
        b, i = at
        if i < len(body.steps(b)): todo.append((b, i + 1))
        else: todo += [(m, 0) for m in body.edges(b) if round or (b, m) not in body.back]
    return seen


def on_jump(prog, body, loan, n):
    """The loan ends on a step from above line n straight to it, or past it."""
    force = body.loans_before()
    past = body.view is not None and "Y" not in body.view and any(prog.src.clean.count("\n", 0, z - 1) + 1 == n for _, z in body.way.yes)      # (past a body, also an empty one)
    jumped = lambda a: past or any(re.search(r"\w", l) for l in prog.src.clean.split("\n")[a:n - 1])      # (rows with code between: else the borrow just ended one row up)
    pairs = prog.pairs(body)
    # (`if c {⏎ r = &t;`: c's row keeps it for the other way, this way loses it.)
    kept = {r[1] for p, r, _, q, s, *_ in pairs if p and s[0] > r[1] and loan in force.get(q, ())}
    return any(p and r[1] < n <= s[0] and (jumped(r[1]) or r[1] in kept) and body.sees(q) and any(loan in force.get(x, ()) for x in on_line(body, r[1], body.view is not None and body.way.loop)) and loan not in force.get(q, ()) for p, r, a, q, s, *_ in pairs)


def part_of(body, v, roots):
    """v is bound to something inside one of `roots`, also by way of hidden values."""
    inside, more = set(roots), True
    while more:
        more = False
        for bl in body.blocks:
            for st in bl["st"]:
                if st["k"] != "assign" or st["to"][1] or st["to"][0] in inside: continue
                x = st["v"]
                for q in [o[1] for o in x.get("ops", ()) if o[0] != "const"] + ([x["p"]] if x.get("p") else []):
                    if q[0] in inside and (q[1] or not body.shown((st["to"][0], ()))): inside.add(st["to"][0]); more = True; break
    return v in inside


def ends(J, A, loans_of, behind_shared, c, body, line):
    """A = (Answer, OK, NO, OPEN)."""
    Answer, OK, NO, OPEN = A
    h = c.k.get("h")
    if h and re.fullmatch(r"[A-Za-z_]\w*", h) and not re.search(rf"\b{h}\b", J.p.src.clean) and any(n == h for n, *_ in body.made):
        return Answer(NO, f"the program has no variable `{h}`: the compiler made it", cause="scope")
    a = ends_plain(J, A, loans_of, behind_shared, c, body, line)
    if a.v != NO: return a
    if line in body.loose: return Answer(OPEN, f"no step of its own on this row: {a.why}")
    return a


def ends_plain(J, A, loans_of, behind_shared, c, body, line):
    Answer, OK, NO, OPEN = A
    how = c.k["how"]
    points, split = J.p.points(body, line)
    if body.view is None and re.search(r"=>\s*\{?\s*return\b", J.p.src.clean.split("\n")[line - 1]):
        # (`Ready(x) => return x,`: the only way over this row leaves the function.)
        points = [(b, i + 1) for b in sorted(body.real) for i, st in enumerate(body.steps(b)) if st["s"][0] == st["s"][2] == line and st.get("to") and st["to"][0] == 0 and i + 1 < len(body.steps(b))] or points
    if not points and c.k["why"] == "gone":
        # (`} else {`: all this row has on this way is the end of a scope.)
        drops = [(b, i) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] in ("dead", "drop") and body.prog.ends_on(body, (b, i), line) and body.sees((b, i))]
        points = [q for b, i in drops for q in ([(b, i + 1)] if i + 1 < len(body.steps(b)) else [(m, 0) for m in body.edges(b)])]
    if not points: return Answer(OPEN, "no way passes here (code that never runs, or no code)")
    force = body.loans_before()
    come = entering(J.p, body, line, c.k.get("strict"))
    here = come | on_line(body, line)
    h, hs, own = c.k.get("h"), None, []
    if h and not h.lower().startswith("the "):
        ps, why = J.p.find(body, h, line)
        if not ps: return Answer(OPEN, why)
        same = {p[0] for p in ps} | {q[0] for n, q, *_ in body.names if n == h}      # (a name the page doesn't tell apart)
        hs, own = same if " from L" not in h else {p[0] for p in ps}, ps
        if c.k["why"] == "new" and not written_on(body, ps, line):
            return Answer(NO, f"{h} gets no new value on L{line}", cause="never")
        if c.k["why"] in ("used", "value"):
            inside = line if body.view is not None and any(c0 <= line <= c1 for c0, c1 in [(J.p.src.clean.count("\n", 0, body.way.test[0]) + 1,) * 2]) else None
            again = [used_again(body, p, [at], c.k["why"] == "value", inside) for at in points for p in ps]
            if c.k["why"] == "value" and written_on(body, ps, line):
                # ("with this value": the one it has before this line gives it another)
                first = coming(J.p, body, line)
                again = [used_again(body, p, first, True, line) for p in ps]
            if again and all(again): return Answer(NO, f"{h} is used again on L{again[0]}", cause="kept")
    note = ""
    for x in names(c.k["x"]):
        ps, why = J.p.find(body, x, line)
        if not ps: return Answer(OPEN, why)
        of = loans_of(body, ps, how)
        ls = {l for at in here for l in force.get(at, ()) if l in of}
        ls |= {l for l in of if any(q in here for q in body.spots[l])}
        if c.k["why"] == "value" and own and written_on(body, own, line):
            # (`r = &t;` where r pointed to t before: the borrow of the old value ends, whatever the new one borrows.)
            before = {l for l in ls if any(l in force.get(at, ()) and not made_before(body, l, at) for at in here)} - {l for l in ls if all(body.steps(q[0])[q[1]]["s"][0] == line for q in body.spots[l])}
            if before or any(on_jump(J.p, body, l, line) for l in of): ls = before
        if c.k["why"] == "old":
            start = min([a[0] for a, _, k in body.lets if k == line], default=line)
            # (Rustc writes the drop of the old value where the statement begins.)
            old = {(b, i) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] == "drop" and st.get("replace") and st["s"][0] == start and body.sees((b, i)) and (not own or any(overlap(tup(st["p"]), p) for p in own))}
            before = {l for l in of if any(l in force.get(at, ()) for at in here | old) and not all(start <= body.steps(q[0])[q[1]]["s"][0] <= line for q in body.spots[l])}
            if before: ls, here = before, here | old
        if c.k["why"] == "loop":
            # (`for a in &v { if v.len() > 1 { break; } }`: the loop's own borrow, not the one of this call.)
            ls = {l for l in ls if any(body.steps(q[0])[q[1]]["s"][0] != line for q in body.spots[l])} or ls
        if not ls:
            other = loans_of(body, ps)
            if not of and any(l in force.get(at, ()) for l in other for at in here) or not of and any(q in here for l in other for q in body.spots[l]):
                return Answer(NO, f"{x} isn't borrowed {how} here", cause="how")
            if behind_shared(body, ps) or not of or how == "immutably" and any("*" in body.loans[l]["of"][1] for l in of): return Answer(OPEN, "rustc keeps no loan for this borrow")
            if not c.k.get("strict") and any(on_jump(J.p, body, l, line) for l in of):
                # The way that comes to this line has just lost the borrow.
                if hs:
                    if not any(n == h and lo <= line <= hi for n, _, _, (lo, hi), _ in body.names) and " from L" not in h:
                        return Answer(NO, f"on the way to L{line} there is no {h}: it never holds the borrow of {x} there", cause="paths")
                    if not any(v in hs for l in of for at in force if l in force[at] for _, v in keepers(body, l, at)): return Answer(OPEN, f"{h} doesn't keep this borrow")
                note = JUMP
                continue
            return Answer(NO, f"no borrow of {x} is in force on L{line}: it ended before", cause="until")
        if c.k["why"] == "new" and not any(l in force.get(at, ()) for l in ls for at in come if not made_before(body, l, at)) and not cut(body, ls, own, line):
            return Answer(NO, f"the borrow of {x} is made on L{line} itself and not used: no new value ends it", cause="never")
        if c.k["why"] == "new" and all(any(prefix(p, body.loans[l]["of"]) and "*" in body.loans[l]["of"][1][len(p[1]):] for p in own) for l in ls):
            continue      # (`w = &mut h;` with a borrow of *w: rustc forgets it, *w is another place now)
        mine = ls
        if hs is not None:
            mine = {l for l in ls if any(v in hs for at in here for _, v in keepers(body, l, at))}
            if not mine:
                # Never read with this loan at all: then nothing keeps it, and it ends where it is made.
                mine = {l for l in ls if any(l not in force.get(at, ()) for at in points) and not any(keepers(body, l, at) for at in here if l in force.get(at, ()))}
                if not mine and c.k["why"] == "used" and own:
                    got = {p[0] for p in own for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] == "assign" and tup(st["to"]) == p and (b, i) in here}
                    to = {r for v in got for r in body.locals[v]["regions"]}
                    mine = {l for l in ls if to and not body.flows(body.loans[l]["region"]).isdisjoint(to)}
                if not mine:
                    who = {k for l in ls for at in here if l in force.get(at, ()) for k in keepers(body, l, at) if k[0]}
                    if not who: return Answer(OPEN, f"only hidden values keep the borrow of {x} here")
                    return Answer(NO, f"on L{line} the borrow of {x} is kept by {told(who)}, not by {h}", cause="until")
        if c.k["why"] == "gone" and hs and body.view is not None:
            # (On a way that leaves here: behind the drop, not on the way there.)
            drops = [(b, i) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] == "drop" and st["p"][0] in hs and body.prog.ends_on(body, (b, i), line) and body.sees((b, i))]
            if drops: points = [q for b, i in drops for q in ([(b, i + 1)] if i + 1 < len(body.steps(b)) else [(m, 0) for m in body.edges(b)])]
        still = [l for l in mine if all(l in force.get(at, ()) for at in points)]
        some = [l for l in mine if any(l in force.get(at, ()) for at in points)]
        if some and len(still) == len(mine) or some and len(some) == len(mine) or some and c.k.get("strict"):
            l = some[0]
            who = {k for at in points if l in force.get(at, ()) for k in keepers(body, l, at)}
            if not any(n for n, _ in who): return Answer(OPEN, "a hidden value still keeps the borrow: it ends with the statement")
            return Answer(NO, f"behind L{line} the borrow of {x} is still in force: {told(who)} keeps it", cause="kept")
    return Answer(OK, note)


def lasts(J, A, c, body, line, right):
    """The end a text gives for the loans `right`, made on this line."""
    Answer, OK, NO, OPEN = A
    end, k = c.k.get("end"), c.k.get("end_line")
    force = body.loans_before()
    if end == "use" and len(names(c.k["end_of"])) > 1:
        # ("until a and b's last use on L9": each of them.)
        got = [lasts(J, A, type(c)(c.kind, c.form, c.sentence, (), **{**c.k, "end_of": h}), body, line, right) for h in names(c.k["end_of"])]
        return next((a for a in got if a.v == OK), got[0])
    if end == "use":
        h = c.k["end_of"]
        ps, why = J.p.find(body, h, k)
        if not ps:
            m = re.match(r"[A-Za-z_]\w*", h)
            if m and not any(re.search(rf"\b{m[0]}\b", t) for t in J.p.src.rows[body.lo - 1:body.hi]): return Answer(NO, f"there is no {h} in {body.name}", cause="scope")
            return Answer(OPEN, why)
        same = {p[0] for p in ps} | {q[0] for n, q, *_ in body.names if n == h}
        # (A line of a loop is come back to: what counts is the way that doesn't.)
        points = [at for at in J.p.points(body, k)[0] if not any(q[0] != at[0] and q in on_line(body, k) for q in after(body, [at]))]
        at_k = entering(J.p, body, k) | on_line(body, k)
        on = {l for l in right if any(l in force.get(at, ()) for at in at_k)}
        keep = {q for l in on for at in at_k if l in force.get(at, ()) for q in keepers(body, l, at) if q[0]}
        if not any(read_on(body, v, k) for v in same):
            return Answer(NO, f"{h} isn't used on L{k}" + (f": {told(keep)} keeps the borrow until there" if keep else ""), cause="until")
        if not on: return Answer(NO, f"on L{k} this borrow is over already", cause="until")
        if keep and not any(v in same for l in on for at in at_k if l in force.get(at, ()) for _, v in keepers(body, l, at)):
            return Answer(NO, f"{told(keep)} keeps the borrow until L{k}, not {h}", cause="until")
        # In a loop: used further down before the line is come back to.
        # (`while let … = it.next()`: the way that leaves the loop uses it no more.)
        rows, seen, again, free = on_line(body, k), set(), None, False
        held, todo = lambda at: any(l in force.get(at, ()) for l in on), []
        for b, i in rows:
            for q in [(b, i + 1)] if i + 1 < len(body.steps(b)) else [(m, 0) for m in body.edges(b)]:
                if q not in rows and held(q): todo.append(q)
                elif held((b, i)) and not held(q): free = True
        while todo:
            at = todo.pop()
            live = {l for l in on if l in force.get(at, ())}
            if not live: free = True
            if at in seen or at in rows or not live: continue
            seen.add(at)
            steps = body.steps(at[0])
            if at[1] >= len(steps): todo += [(m, 0) for m in body.edges(at[0])]; continue
            st = steps[at[1]]
            r = (st["fs"] if st["k"] == "call" else st["s"])[0]
            if r > k and st["k"] not in ("dead", "live", "drop") and any(p[0] == v and v in same for l in live for n, v in keepers(body, l, at) for p in places(st)):
                again = r; continue
            todo.append((at[0], at[1] + 1))
        if again and not free: return Answer(NO, f"{h} is used again on L{again}", cause="kept")
        if points and all(any(l in force.get(at, ()) for l in on) for at in points):
            who = {q for l in on for at in points if l in force.get(at, ()) for q in keepers(body, l, at)}
            if not any(n for n, _ in who): return Answer(OPEN, "a hidden value still keeps the borrow: it ends with the statement")
            return Answer(NO, f"behind L{k} the borrow is still in force: {told(who)} keeps it", cause="kept")
        return Answer(OK)
    if end == "new":
        h = c.k["end_of"]
        ps, why = J.p.find(body, h, k)
        if not ps: return Answer(OPEN, why)
        if not written_on(body, ps, k): return Answer(NO, f"{h} gets no new value on L{k}", cause="until")
        points = J.p.points(body, k)[0]
        still = [l for l in right if points and all(l in force.get(at, ()) for at in points)]
        if still:
            who = {q for l in still for at in points for q in keepers(body, l, at)}
            if any(n for n, _ in who): return Answer(NO, f"behind L{k} the borrow is still in force: {told(who)} keeps it", cause="kept")
        return Answer(OK)
    if end in ("line", "drop"):
        # Over on this line: it was there until then, and isn't behind it.
        on = {l for l in right if any(l in force.get(at, ()) for at in entering(J.p, body, k) | on_line(body, k))}
        # (`map.insert(&**name, i)` in a loop: rustc forgets the borrow of *name when name gets its next value; the map's type still asks for it.)
        if not on and all(body.loans[l].get("quiet") for l in right) and any(read_on(body, n[1][0], k) and not n[1][1] and any(not body.flows(body.loans[l]["region"]).isdisjoint(body.locals[n[1][0]]["regions"]) for l in right) for n in body.names): return Answer(OK)
        if not on: return Answer(NO, f"on L{k} this borrow is over already", cause="until")
        points = J.p.points(body, k)[0]
        if points and all(any(l in force.get(at, ()) for l in on) for at in points) and not leaves(J, body, on, k):
            who = {q for l in on for at in points if l in force.get(at, ()) for q in keepers(body, l, at)}
            if any(n for n, _ in who): return Answer(NO, f"behind L{k} the borrow is still in force: {told(who)} keeps it", cause="kept")
        return Answer(OK)
    if end == "used":
        h, same = c.k["end_of"], set()
        for x in names(h):
            ps, why = J.p.find(body, x, line)
            if not ps: return Answer(OPEN, why)
            same |= {p[0] for p in ps} | {q[0] for n, q, *_ in body.names if n == x}
        for l in right:
            has = [at for at in force if l in force[at] and any(v in same for _, v in keepers(body, l, at))]
            for at in sorted(after(body, [q for q in body.spots[l] if body.sees(q)])):
                if l not in force.get(at, ()) or at[1] >= len(body.steps(at[0])): continue
                r = body.row(body.steps(at[0])[at[1]])
                if not r or r[0] <= line or J.spans(body, body.loans[l]["at"], r[0]): continue
                # (A parameter shares its lifetime with the caller's borrows: it got none here.)
                given = lambda v: 1 <= v <= body.args and v not in same and not any(st.get("to") and st["to"][0] == v for b in body.real for st in body.steps(b))
                ks = {q for q in keepers(body, l, at) if q[0] and not given(q[1])}
                if any(v in same for _, v in ks) or any(q in after(body, [at]) for q in has): continue      # (h has it, or gets it later)
                if ks and all(part_of(body, v, same) for _, v in ks): return Answer(OPEN, f"{told(ks)}, a part of {h}, keeps the borrow longer")
                if ks: return Answer(NO, f"on L{r[0]} {told(ks)} keeps the borrow, {h} doesn't", cause="until")
    return Answer(OK)


def ended(J, A, loans_of, behind_shared, c, body, line):
    """"s isn't borrowed any more after this"."""
    Answer, OK, NO, OPEN = A
    points, _ = J.p.points(body, line)
    if not points: return Answer(OPEN, "no way passes here (code that never runs, or no code)")
    force, here = body.loans_before(), entering(J.p, body, line, c.k.get("strict")) | on_line(body, line, body.view is not None and body.way.loop)
    for x in names(c.k["x"]):
        ps, why = J.p.find(body, x, line)
        if not ps: return Answer(OPEN, why)
        of = loans_of(body, ps)
        # (Borrowed through what it points to: that is another borrow.)
        before = {l for at in here for l in force.get(at, ()) if l in of} | {l for l in of if any(q in here for q in body.spots[l])}
        still = {l for at in points for l in force.get(at, ()) if l in of}
        if not before and not any(on_jump(J.p, body, l, line) for l in of): return Answer(OPEN, "rustc keeps no loan for this borrow") if behind_shared(body, ps) or not of else Answer(NO, f"{x} isn't borrowed on L{line}: it ended before", cause="until")
        # (`break;`: what this way drops, it drops on this row.)
        if still and leaves(J, body, still, line): still = ()
        if still:
            who = {k for at in points for l in still if l in force.get(at, ()) for k in keepers(body, l, at)}
            if not any(n for n, _ in who): return Answer(OPEN, "a hidden value still keeps the borrow: it ends with the statement")
            return Answer(NO, f"behind L{line} {x} is still borrowed: {told(who)} keeps the borrow", cause="kept")
    return Answer(OK)


def stretches(J, A, loans_of, behind_shared, c, body, line):
    """"The borrow lasts until h's last use on L9", "r may come from s, so this borrow goes on …"."""
    Answer, OK, NO, OPEN = A
    src, dst = c.k.get("mark", (None, None))
    points, _ = J.p.points(body, line)
    # ("f borrows b immutably for x.v. The borrow lasts until …": the one just told.)
    src = c.k.get("of_x", src)
    # ("v.items may come from a, so this borrow goes on": the borrow of a.)
    if c.k.get("of") and src not in names(c.k["of"]) and any(J.p.find(body, x, line)[0] and loans_of(body, J.p.find(body, x, line)[0]) for x in names(c.k["of"])): src = c.k["of"]
    ps = [p for x in names(src) for p in J.p.find(body, x, line)[0]] if src else []
    if not points or not ps: return Answer(OPEN, "which borrow is meant isn't clear")
    force = body.loans_before()
    right = {l for l in loans_of(body, ps) if any(body.sees(q) and J.spans(body, q, line) for q in body.spots[l]) or any(l in force.get(at, ()) for at in points)}
    if c.k.get("h"):
        a = J.targets(body, c.k["h"], names(c.k["of"]), None, line, points, False)
        if a.v == NO:
            of, _ = J.p.find(body, c.k["h"], line)
            to = {r for p in of or [] for r in body.locals[p[0]]["regions"]}
            for x in names(c.k["of"]):
                xs = [p for p in J.p.find(body, x, line)[0] or [] if p[1][:1] == ("*",) and behind_shared(body, [p])]
                if xs and any(not body.flows(r).isdisjoint(to) for p in xs for r in body.locals[p[0]]["regions"]): return Answer(OK)
        if a.v == NO: return a
        hs = {p[0] for p in J.p.find(body, c.k["h"], line)[0]}
        right = {l for l in right if any(v in hs for at in points for _, v in keepers(body, l, at))} or right
    if not right: return Answer(OPEN, "rustc keeps no loan for this borrow")
    made = {l for l in right if any(J.spans(body, q, line) for q in body.spots[l])}
    return lasts(J, A, c, body, line, made or right)


def keeps(J, A, loans_of, behind_shared, c, body, line):
    """"If its pattern matches, s keeps this borrow": s is bound from the value
    tested here, and what it holds is a borrow made for the test."""
    from . import fork
    Answer, OK, NO, OPEN = A
    src, s, h = J.p.src, J.p.src.clean, c.k["h"]
    row = lambda o: s.count("\n", 0, o) + 1
    name = re.match(r"\W*(\w+)", h)[1]
    pats = [(x, p) for x in fork.tests(src) if x.at <= src.offset(min(line + 1, len(src.rows))) and row(x.end - 1) >= line
            for p in [o[2] for o in x.ops if o[2]] + [a[1] for a in x.arms]]
    # (`n if let Some(w) = words.last() => …`: a pattern in an arm's guard.)
    pats += [(x, g[1]) for x in fork.tests(src) if x.kind == "match" for a in x.arms if a[2] and row(a[2][0]) <= line <= row(a[2][1] - 1) for g in re.finditer(r"\blet\b([^=]*)=(?!=)", src.text[a[2][0]:a[2][1]])]
    pats = [(x, p) for x, p in pats if re.search(rf"\b{name}\b", p)]
    if not pats and re.search(r"\bmatches!", J.p.src.rows[line - 1]): return Answer(OPEN, "a macro's pattern")
    if not pats: return Answer(NO, f"no pattern tested here binds {h}", cause="holder")
    ps = sorted({q for x, _ in pats for n, q, d, *_ in body.names if n == name and row(x.at) <= d <= row(x.end - 1)}) or J.p.find(body, h, line)[0]
    if not ps: return Answer(OPEN, f"no variable {h} in rustc's code")
    if body.holders() is None or body.too_many: return Answer(OPEN, "too many paths")
    roots = {p[0] for p in ps}
    mine = {l for ss in body.holders().values() for x in ss for q, l in x if q[0] in roots}
    # (Never read again: nobody follows it, but it has the reference.)
    if not mine: mine = {l for hs in body.held().values() for q, l in hs if q[0] in roots}
    if not mine:
        if not body.locals[ps[0][0]]["regions"]: return Answer(NO, f"{h} is a `{body.locals[ps[0][0]]['ety']}`: it holds no borrow", cause="holder")
        return Answer(OPEN, f"no borrow is traced into {h}")
    a = (c.k.get("mark") or ("", None))[0]
    lent = loans_of(body, J.p.find(body, a, line)[0]) if a and a != h else set()
    if not mine & lent and not any(J.spans(body, q, line) for l in mine for q in body.spots[l]): return Answer(OPEN, f"what {h} holds is borrowed on another line")
    # ("key keeps this borrow", where the pattern gives value a part of it as well.)
    a, b = c.k.get("mark") or ("", None)
    if b or a == h: return Answer(OK)      # (the holder's own mark: it speaks of this one)
    said = {re.match(r"\W*(\w+)", x)[1] for x in names(c.k.get("all") or h)}
    here = mine & lent or mine
    more = {n for x, p in pats for n, q, d, *_ in body.names if n not in said and row(x.at) <= d <= row(x.end - 1) and re.search(rf"\b{n}\b", p) and not q[1]
            and any(l in here and v[0] == q[0] for at, ss in body.holders().items() for s2 in ss for v, l in s2)}
    if more: return Answer(NO, f"{', '.join(sorted(more))} keeps this borrow too, and isn't named", cause="left out")
    return Answer(OK)

