"""Whole moves made while computing a possibly conditional assignment.

The source can be lost before the store, e.g. in (x, next()?). The
receiving clause must identify that operand again in its actual slot.
A branch inside a member requires an independent receipt for every
writer of the joined operand.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors
from rv3_link_branch_products import continues, record
from rv3_link_copies import location
from rv3_link_destructure import alternatives
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_members import position
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, lowered, outcomes, written_row
from rv3_receipts import binding_end, inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def moves(b, a):
    yield from losses(b, a, origin)


def losses(b, a, source):
    w = b.events[a]
    n = using(b, a)
    if n is None:
        return
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    s = b.site(n)
    v = b.v[l]
    if (not noncopy(e) or p["projection"] or e["fields"] or not b.root(l)
            or v["copy_type"] or v["guard_ref"] or not v["user"] and not v["arg"]
            or not erased(e["type"]) == erased(w["type"]) == v["ty"]
            or w["repr"] != e["repr"]
            or s["macros"] or s["span"] != s["callsite"] or b.site(a) != s
            or w["fields"] or w["unsize_slice"] or w["successor"] is not None):
        return
    if any(j != n and b.events[j]["k"] == "Move" and b.events[j]["place"] == p
           and written_row(b, j) == written_row(b, n) for j in b.users[l]):
        return
    u = only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == s["span"])
    for t, src in anchors(b, l):
        if not u or not dot(b, n, t.m):
            continue
        mutable = source(b, n, t.m, t.m.binding)
        if mutable is None:
            continue
        term = "resource" if e["repr"]["glue"] else "value"
        intro = quote(f"{src}’s {term} has moved.")
        brief = quote(f"{src} moved.")
        for until in (False, True) if mutable else (False,):
            loss = f"You can’t use {src}" + (" until you assign it a new value." if until else ".")
            end = "Unusable until reassigned." if until else "Unusable."
            hit = t.match([intro, quote(loss)], [brief, quote(end)],
                          context=lambda m, seq, j, w: not seq[j+1][0] and location(b, n, u, m, seq[j][0]))
            cue = agreement(t, hit)
            if cue is not None:
                yield n, t, src, cue, hit


def target(b, put, m):
    w = b.events[put]
    k = m.binding
    p = w["place"]
    if (not k or k.local != p["local"] or k.body != b.body or p["projection"] or not dot(b, put, m)
            or b.d.by_definition.get((b.body, k.start, k.stop)) != k
            or b.root(k.local) != k.name or b.v[k.local]["ty"] != erased(w["type"])):
        return
    if w["op"] == "Aggregate":
        pat = b.v[k.local].get("pattern")
        if not pat:
            return
        return only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                    and list(h[:2]) == b.site(put)["span"] and h[6:10] == b.d.decls.get(k)
                    and list(h[10:12]) == pat["span"] and h[10] <= k.start < k.stop <= h[11])
    op = written(b, put)
    if op and op[-1] == "assign" and op[6:8] == tuple(b.site(put)["span"]):
        return only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == op[6:8]
                    and u[5:7] == (k.start, k.stop) and u[-1] == k.name)


def pending(b, put, first, n):
    """One later ? separates this loss from the final assignment."""
    return later_question(b, put, b.site(first)["span"], n)


def later_question(b, put, span, n):
    x, y = span
    a, z = b.site(n)["span"]
    q = only(h for h in b.d.hir["question"] if h[4] == b.owner and x <= a < z < h[0] < h[1] <= y)
    case = only(c for c in outcomes(b, b.events[put]["at"][0]) if lowered(b, c, "QuestionMark"))
    if (not q or not case or case[:2] != ("variant", "Continue")
            or not path_to(b, n, put, case)):
        return
    d = case[4]
    e = b.events[d]
    if (e.get("op") != "Discriminant" or not e.get("input") or e["input"]["projection"]
            or b.site(d)["span"] != list(q[:2])):
        return
    j = only(b.defs[e["input"]["local"]])
    return (j is not None and b.events[j]["k"] == "CallResult" and b.reaches(j, d)
            and b.events[j]["place"] == e["input"] and b.site(j)["span"] == list(q[:2])
            and b.blocks[b.events[j]["at"][0]].get("lang") == "TryBranch"
            and b.events[j]["callee"] == "std::ops::Try::branch")


def pair(b, put, path, a, joined):
    l = b.events[put]["place"]["local"]
    for n, t, src, cue, loss in moves(b, a):
        if bool(cue) != joined:
            continue
        for recv in b.participants[l]:
            m = recv.m
            if not target(b, put, m) or not (goal := position(b, put, path, m)):
                continue
            offer = t.match([quote(f"Rust moves {src}."), quote(f"its value goes to {goal}.")],
                            "[Mm]" + quote(f"ove {src} for a possible assignment to {goal}."))
            if (not continues(t, offer, cue)
                    or t.words[0][offer[1][0]+1][0] != "If the assignment completes, "):
                continue
            body = f"{goal} receives the value moved from {src}"
            end = binding_end(b, put, m.binding)
            if end and m.line < end:
                line = only(i for i, p in b.d.physical.items() if p == end)
                if line is None:
                    continue
                full = body + f" once the let ends on L{line}."
                short = f"{goal} gets the value moved from {src} at binding (L{line})."
            else:
                full = body + "."
                short = f"store the value moved from {src} in {goal}."
            hit = recv.match(quote(full), quote(short))
            head = agreement(recv, hit)
            if joined:
                if head != cue or not check_path(b, n, t.m, head):
                    continue
            elif (head != "When ? succeeds, " or not check_path(b, put, m, head)
                  or not pending(b, put, path[0][0], n)):
                continue
            yield n, cue, [loss, offer, hit]


def writers(b, j, span):
    """Check the complete set of definitions reaching a product member."""
    e = b.events[j]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    if (p["projection"] or e["fields"] or not b.scratch(l) or not noncopy(e) or v["copy_type"]
            or erased(e["type"]) != v["ty"] or v["source"]["macros"]
            or not v["source"]["span"] == v["source"]["callsite"] == list(span)
            or only(k for k in b.users[l] if b.events[k]["k"] in READS | LEND) != j):
        return
    starts = b.defs[l]
    if not starts or any(b.events[a]["k"] != "Assignment" or b.events[a]["place"] != p
                         or b.events[a]["type"] != e["type"] or b.site(a)["macros"]
                         or b.events[a]["unsize_slice"] or b.events[a]["fields"]
                         or b.events[a]["successor"] is not None
                         or b.site(a)["span"] != b.site(a)["callsite"] for a in starts):
        return
    if len(starts) == 1:
        i = only(starts)
        if (b.definition(j) == i and sole(b, i) == j and b.site(i)["span"] == list(span)):
            return starts
        return
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == span]
    if (len(starts) != len(legs) or len({h[5] for h in legs}) != 1
            or not alternatives(b, l, j, starts)):
        return
    for a in starts:
        x, y = b.site(a)["span"]
        leg = only(h for h in legs if h[0] <= x < y <= h[1])
        if not leg:
            return
        legs.remove(leg)
    return starts


def trace(b, put, path, j):
    i, pos = path[-1]
    span = member(b, i, j)
    if not span or b.site(i) != b.site(j) or b.events[j]["ordinal"] != pos:
        return
    starts = writers(b, j, span)
    if not starts:
        return
    identities, refs, cues = [], [], set()
    for a in starts:
        if a in (w for w, _ in path):
            return
        if b.events[a].get("aggregate"):
            if len(starts) != 1:
                return
            steps = inputs(b, a)
            if not steps or b.events[a]["aggregate"]["constants"]:
                return
            all_parts = True
            for idx, n in steps.items():
                nested = trace(b, put, [*path, (a, idx)], n)
                if not nested:
                    all_parts = False
                    continue
                ids, proof = nested
                if any(k in identities for k in ids) or any(h in refs for h in proof):
                    return
                identities.extend(ids)
                refs.extend(proof)
            if not all_parts:
                return
        else:
            leaf = only(pair(b, put, path, a, len(starts) > 1))
            if not leaf or leaf[1] in cues:
                return
            n, cue, hits = leaf
            cues.add(cue)
            identities.append(n)
            refs.extend(hits)
        identities.append(a)
    identities.append(j)
    support = [put, *(w for w, _ in path)]
    if record(b, identities, refs, "move into a conditional product member", support):
        return identities, refs


def conditional_moves(b):
    if not any("If the assignment completes, " in t.m.words[0] for t in b.target):
        return
    for put in b.kind["Assignment"]:
        e = b.events[put]
        if (e["place"]["projection"] or not b.root(e["place"]["local"])
                or e["fields"] or e["unsize_slice"] or e["successor"] is not None or b.site(put)["macros"]
                or b.site(put)["span"] != b.site(put)["callsite"]):
            continue
        first = put
        via = []
        if e["op"] == "Use":
            j = using(b, put)
            op = written(b, put)
            if j is None or not op or op[-1] != "assign" or not noncopy(b.events[j]):
                continue
            first = b.definition(j)
            if (first is None or sole(b, first) != j or not path_to(b, first, j)
                    or b.events[j]["fields"] or b.events[j]["place"]["projection"]
                    or b.events[first]["place"] != b.events[j]["place"]
                    or b.site(j) != b.site(put) or b.site(first)["macros"]
                    or b.site(first)["span"] != b.site(first)["callsite"]
                    or b.site(first)["span"] != list(op[10:12])
                    or not b.events[first]["type"] == b.events[j]["type"] == e["type"]):
                continue
            via.append(j)
        if not b.events[first].get("aggregate"):
            continue
        steps = inputs(b, first)
        if not steps:
            continue
        done = [trace(b, put, [(first, pos)], j) for pos, j in steps.items()]
        if via and all(done) and not b.events[first]["aggregate"]["constants"]:
            record(b, [first, *via, put], [h for _, refs in done for h in refs],
                   "conditional product reaches replacement", [k for ids, _ in done for k in ids])
