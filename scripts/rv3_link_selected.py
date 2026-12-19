"""Assignment of a non-Copy value selected by a written if or match.

Trace every writer of the scratch result to the unique normal assignment.
The loss and the offer belong at the operand, the receipt at the LHS.
Never use the move into the common slot as evidence for a drop.
"""
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, resolved_use
from rv3_link_branch_ends import unique
from rv3_link_destructure import alternatives
from rv3_link_nested import producer
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, written_row
from rv3_transfers import consequence, noncopy, using
from rv3_writes import written


def joined(b, put):
    w = b.events[put]
    goal = w["place"]
    k = goal["local"]
    if not b.root(k) or goal["projection"] or w["fields"] or b.v[k]["guard_ref"]:
        return
    j = using(b, put)
    if (j is None or w["unsize_slice"] or b.site(put)["macros"] or b.site(j) != b.site(put)):
        return
    sent = b.events[j]
    p = sent["place"]
    l = p["local"]
    if (p["projection"] or sent["fields"] or not b.scratch(l) or not noncopy(sent)
            or b.v[k]["copy_type"] or b.v[l]["copy_type"] or b.v[k]["ref"]
            or not b.v[k]["ty"] == erased(w["type"]) == erased(sent["type"]) == b.v[l]["ty"]
            or only(q for q in b.users[l] if b.events[q]["k"] in READS | LEND) != j):
        return
    defs = b.defs[l]
    edit = written(b, put)
    origin = b.v[l]["source"]
    left = b.site(put)
    if (len(defs) < 2 or not edit or edit[-1] != "assign" or origin["macros"]
            or not list(edit[6:8]) == left["span"] == left["callsite"]
            or not list(edit[10:12]) == origin["span"] == origin["callsite"]
            or not resolved_use(b, k, left["span"], True) or not alternatives(b, l, j, defs)):
        return
    legs = [r for r in b.d.hir["leg"] if r[4] == b.owner and r[7:9] == edit[10:12]]
    if (len(legs) != len(defs) or len({r[5] for r in legs}) != 1
            or {r[6] for r in legs} != set(range(len(defs)))):
        return
    inputs = []
    for i in defs:
        a = b.events[i]
        span = b.site(i)["callsite"]
        leg = only(v for v in legs if v[0] <= span[0] < span[1] <= v[1])
        if (not leg or leg[-1] not in ("if", "else", "match") or a["place"] != p
                or a["type"] != sent["type"]):
            return
        legs.remove(leg)
        if a["k"] == "CallResult":
            c = call(b, i)
            if not c or c.result != i or not producer(b, c):
                return
            inputs.append((i,))
            continue
        n = using(b, i)
        if (n is None or a["k"] != "Assignment" or a["fields"] or a["unsize_slice"]
                or b.site(n) != b.site(i) or b.site(n)["macros"]):
            return
        r = b.events[n]
        src = r["place"]["local"]
        if (not b.root(src) or r["place"]["projection"] or r["fields"] or not noncopy(r)
                or r["type"] != a["type"] or b.v[src]["ty"] != b.v[l]["ty"]
                or b.v[src]["copy_type"] or b.v[src]["guard_ref"] or span != b.site(n)["span"]
                or not resolved_use(b, src, span, True)):
            return
        inputs.append((i, n))
    return j, inputs


def dots(b, n):
    l = b.events[n]["place"]["local"]
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        if (not key or m.endpoints != (m.handle, None) or m.line != m.end or not on_site(b, n, m)
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["use"] if h[4] == b.owner and h[5:7] == (key.start, key.stop)
                            and h[-1] == key.name and list(h[:2]) == b.site(n)["span"])):
            continue
        yield t, name


def receipts(b, n, origin, t, dest):
    if b.events[n]["k"] == "CallResult":
        fn = producer(b, call(b, n))
        hit = t.match(quote(dest + " receives the result of " + fn + "."),
                      "[Ss]" + quote("tore the result of " + fn + " in " + dest + "."),
                      context=qualifier(b, n))
        if hit and unique(t, hit):
            cue = t.words[0][hit[1][0]][0]
            if cue and not any(check_path(b, q, t.m, cue) for *_, q in origin if q != n):
                yield (hit,)
        return
    for s, src in dots(b, n):
        lost = consequence(b, n, src, dest, written_row(b, n))
        if not lost or lost[0] != s.target or not unique(s, lost):
            continue
        cue = s.words[0][lost[1][0]][0]
        if not cue or any(check_path(b, other, t.m, cue) for *_, other in origin if other != n):
            continue
        ctx = qualifier(b, n)
        offer = s.match("[Tt]" + quote("his provides the value moved from " + src + " for " + dest + "."),
                        "[Tt]" + quote("he value moved from " + src + " supplies " + dest + "."), context=ctx)
        if not offer or not unique(s, offer):
            continue
        # The offer can be the direct continuation of the loss.
        if any(seq[j][0] != cue and (seq[j][0] or j != start + count)
               for seq, (j, _), (start, count) in zip(s.words, offer[1:], lost[1:], strict=True)):
            continue
        if s.m.binding == t.m.binding:
            hit = t.match("[Tt]" + quote("his restores " + dest + " with the value moved out of it."),
                          "[Tt]" + quote("he original value moves back into " + dest + "."), context=ctx)
        else:
            hit = t.match(quote(dest + " receives the value moved from " + src + "."),
                          "[Ss]" + quote("tore the value moved from " + src + " in " + dest + "."), context=ctx)
        if hit and unique(t, hit) and t.words[0][hit[1][0]][0] == cue:
            yield lost, offer, hit


def assignments(b):
    for put in b.kind["Assignment"]:
        if b.rows[put]["rule"] or b.reasons[put]:
            continue
        path = joined(b, put)
        if not path:
            continue
        j, origin = path
        ix = [q for leg in origin for q in leg] + [j, put]
        if any(b.reasons[q] or b.rows[q]["rule"] for q in ix):
            continue
        for t, dest in dots(b, put):
            hits = [only(receipts(b, n, origin, t, dest)) for *_, n in origin]
            if not all(hits):
                continue
            refs = [ref for group in hits for ref in group]
            if all(refs.count(r) == 1 for r in refs):
                b.record(ix, refs, "assignment delivered from every written alternative")
                break
