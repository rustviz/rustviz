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
import re
from .mir import overlap, prefix, tup


def keepers(body, loan, at):
    """Variables that keep the loan alive here: {(name or None, local)}."""
    rs = body.flows(body.loans[loan]["region"])
    return {(body.shown((v, ())), v) for v in body.live_before(True).get(at, ()) if not rs.isdisjoint(body.locals[v]["regions"])}


def made_before(body, l, at):
    """The point lies behind the borrow, on the very same way of the line."""
    b, i = body.loans[l]["at"]
    return at[0] == b and at[1] > i and body.steps(b)[i]["s"][0] == body.steps(b)[min(at[1], len(body.steps(b)) - 1)]["s"][0]


def told(ks): return ", ".join(sorted({n or "a hidden value" for n, _ in ks})) or "the caller"


def on_line(body, n):
    """Points on line n: before and after each of its steps."""
    out = set()
    for b in body.real:
        for i, st in enumerate(body.steps(b)):
            r = body.row(st)
            if r and r[0] <= n <= r[1]: out.add((b, i))
    return out


def entering(prog, body, n):
    """Points where a path comes to line n, and those just before the gap."""
    out = set()
    behind = set(prog.points(body, n)[0])
    for p, r, a, q, s, *_ in prog.pairs(body):
        if s[0] <= n <= s[1] and not (r and r[0] <= n <= r[1]): out.add(q)
        if p and (a in behind or q in behind): out.add(p)
    return out


def read_on(body, local, n):
    """The variable is read or borrowed on line n."""
    for b in body.real:
        for st in body.steps(b):
            s = st["fs"] if st["k"] == "call" else st["s"]
            if st["k"] not in ("dead", "live") and s[0] <= n <= s[2] and local in body._uses(st)[0]: return True
    return False


def places(st):
    """Places this step reads, borrows or writes into."""
    v = st.get("v") or {}
    out = [o[1] for o in list(v.get("ops", ())) + list(st.get("ops", ())) + [st[f] for f in ("on", "fop") if st.get(f)] if o[0] != "const"]
    if v.get("p"): out.append(v["p"])
    if st["k"] == "fake" and st.get("why") == "mention": out.append(st["p"])
    if st.get("to") and "*" in st["to"][1]: out.append(st["to"])
    return [tup(p) for p in out]


def used_again(body, p, starts, value):
    """The line where place p is read again from here; `value`: before it gets a new one."""
    seen, todo = set(), list(starts)
    while todo:
        at = todo.pop()
        if at in seen: continue
        seen.add(at)
        b, i = at
        steps = body.steps(b)
        if i >= len(steps): todo += [(m, 0) for m in body.edges(b)]; continue
        st = steps[i]
        if any(overlap(q, p) for q in places(st)): return (st["fs"] if st["k"] == "call" else st["s"])[0]
        if st["k"] in ("dead", "live") and st["l"] == p[0]: continue
        if value and st.get("to") and prefix(tup(st["to"]), p): continue
        todo.append((b, i + 1))
    return None


def written_on(body, ps, n):
    """The place, or what holds it, is assigned on line n."""
    for b in body.real:
        for st in body.steps(b):
            s = st["s"]
            if st.get("to") and s[0] <= n <= s[2] and any(prefix(tup(st["to"]), p) or prefix(p, tup(st["to"])) and "*" not in st["to"][1][len(p[1]):] for p in ps): return True
    return False


def after(body, starts):
    """Every point a program can reach from these, in steps."""
    seen, todo = set(), list(starts)
    while todo:
        at = todo.pop()
        if at in seen: continue
        seen.add(at)
        b, i = at
        if i < len(body.steps(b)): todo.append((b, i + 1))
        else: todo += [(m, 0) for m in body.edges(b)]
    return seen


def on_jump(prog, body, loan, n):
    """The loan ends on a step from above line n straight to it, or past it."""
    force = body.loans_before()
    return any(p and r[1] < n <= s[0] and any(loan in force.get(x, ()) for x in on_line(body, r[1])) and loan not in force.get(q, ()) for p, r, a, q, s, *_ in prog.pairs(body))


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
    if c.head: return Answer(OPEN, f"holds only under a condition (claims of kind 3): {a.why}")
    if line in body.loose: return Answer(OPEN, f"no step of its own on this row: {a.why}")
    return a


def ends_plain(J, A, loans_of, behind_shared, c, body, line):
    Answer, OK, NO, OPEN = A
    from .claims import names
    how = c.k["how"]
    points, split = J.p.points(body, line)
    if not points: return Answer(OPEN, "no way passes here (code that never runs, or no code)")
    force = body.loans_before()
    come = entering(J.p, body, line)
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
            again = [used_again(body, p, [at], c.k["why"] == "value") for at in points for p in ps]
            if again and all(again): return Answer(NO, f"{h} is used again on L{again[0]}", cause="kept")
    for x in names(c.k["x"]):
        ps, why = J.p.find(body, x, line)
        if not ps: return Answer(OPEN, why)
        of = loans_of(body, ps, how)
        ls = {l for at in here for l in force.get(at, ()) if l in of}
        ls |= {l for l in of if body.loans[l]["at"] in here}
        if not ls:
            if behind_shared(body, ps) or not of or how == "immutably" and any("*" in body.loans[l]["of"][1] for l in of): return Answer(OPEN, "rustc keeps no loan for this borrow")
            if any(on_jump(J.p, body, l, line) for l in of):
                # The way that comes to this line has just lost the borrow.
                if hs and not c.head:
                    if not any(n == h and lo <= line <= hi for n, _, _, (lo, hi), _ in body.names) and " from L" not in h:
                        return Answer(NO, f"on the way to L{line} there is no {h}: it never holds the borrow of {x} there", cause="paths")
                    if not any(v in hs for l in of for at in force if l in force[at] for _, v in keepers(body, l, at)): return Answer(OPEN, f"{h} doesn't keep this borrow")
                continue
            return Answer(NO, f"no borrow of {x} is in force on L{line}: it ended before", cause="until")
        if c.k["why"] == "new" and not any(l in force.get(at, ()) for l in ls for at in come if not made_before(body, l, at)):
            return Answer(NO, f"the borrow of {x} is made on L{line} itself and not used: no new value ends it", cause="never")
        mine = ls
        if hs is not None:
            mine = {l for l in ls if any(v in hs for at in here for _, v in keepers(body, l, at))}
            if not mine:
                # Never read with this loan at all: then nothing keeps it, and it ends where it is made.
                mine = {l for l in ls if any(l not in force.get(at, ()) for at in points) and not any(keepers(body, l, at) for at in here if l in force.get(at, ()))}
                if not mine:
                    who = {k for l in ls for at in here if l in force.get(at, ()) for k in keepers(body, l, at) if k[0]}
                    if not who: return Answer(OPEN, f"only hidden values keep the borrow of {x} here")
                    return Answer(NO, f"on L{line} the borrow of {x} is kept by {told(who)}, not by {h}", cause="until")
        still = [l for l in mine if all(l in force.get(at, ()) for at in points)]
        some = [l for l in mine if any(l in force.get(at, ()) for at in points)]
        if some and len(still) == len(mine) or some and not c.head and len(some) == len(mine):
            l = some[0]
            who = {k for at in points if l in force.get(at, ()) for k in keepers(body, l, at)}
            if not any(n for n, _ in who): return Answer(OPEN, "a hidden value still keeps the borrow: it ends with the statement")
            return Answer(NO, f"behind L{line} the borrow of {x} is still in force: {told(who)} keeps it", cause="kept")
    return Answer(OK)


def lasts(J, A, c, body, line, right):
    """The end a text gives for the loans `right`, made on this line."""
    Answer, OK, NO, OPEN = A
    until = c.k.get("until") or ""
    force = body.loans_before()
    m = re.search(r"until (.+?)’s last use on L(\d+)", until)
    if m:
        h, k = m[1], int(m[2])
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
        if points and all(any(l in force.get(at, ()) for l in on) for at in points):
            who = {q for l in on for at in points if l in force.get(at, ()) for q in keepers(body, l, at)}
            if not any(n for n, _ in who): return Answer(OPEN, "a hidden value still keeps the borrow: it ends with the statement")
            return Answer(NO, f"behind L{k} the borrow is still in force: {told(who)} keeps it", cause="kept")
        return Answer(OK)
    m = re.search(r"for as long as (.+?) uses it", until)
    if m:
        h = m[1]
        ps, why = J.p.find(body, h, line)
        if not ps: return Answer(OPEN, why)
        same = {p[0] for p in ps} | {q[0] for n, q, *_ in body.names if n == h}
        for l in right:
            has = [at for at in force if l in force[at] and any(v in same for _, v in keepers(body, l, at))]
            for at in sorted(after(body, [body.loans[l]["at"]])):
                if l not in force.get(at, ()) or at[1] >= len(body.steps(at[0])): continue
                r = body.row(body.steps(at[0])[at[1]])
                if not r or r[0] <= line or J.spans(body, body.loans[l]["at"], r[0]): continue
                ks = {q for q in keepers(body, l, at) if q[0]}
                if any(v in same for _, v in ks) or any(q in after(body, [at]) for q in has): continue      # (h has it, or gets it later)
                if ks and all(part_of(body, v, same) for _, v in ks): return Answer(OPEN, f"{told(ks)}, a part of {h}, keeps the borrow longer")
                if ks: return Answer(NO, f"on L{r[0]} {told(ks)} keeps the borrow, {h} doesn't", cause="until")
    return Answer(OK)
