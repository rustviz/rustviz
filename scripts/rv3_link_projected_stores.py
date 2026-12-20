"""The exact Ref store at an addressed temporary or projected lender.

Read the original receipt or start again. Private Ref rvalues are one
instruction with the indicated issue. A named slot additionally needs
an independent receipt on its own column. No credit for another operand
or for any subsequent assignment, reborrow, call or loan end.
"""
from rv3_borrows import issued
from rv3_link_issuance import paired, reference
from rv3_link_payloads import agreement
from rv3_observe import LEND, only, quote


def field(b, i, a, key, fields):
    e = b.events[i]
    kind = "immutable" if e["kind"] == "Shared" else "mutable"
    chain = fields.supplied(b, i, a)
    for t in b.participants[key.local]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None)
                or not (name := fields.lender(b, i, m, key))):
            continue
        full = "[Tt]he " + quote(kind + " borrow of " + name + " starts here.")
        short = quote(name + " borrowed (" + kind + ").")
        hit = paired(b, i, t, full, short)
        if agreement(t, hit) not in (None, "On this path, "):
            yield [hit], [i], "reference store at a field of a borrowed product"
        if chain:
            c, _, seq = chain
            for words in fields.adjusted(b, m, chain, name):
                hit = paired(b, i, t, *words)
                if agreement(t, hit) not in (None, "On this path, "):
                    yield [hit], [i, *seq[2:], c.result], "reference store at an adjusted field address"


def evidence(b, i, a):
    # The product supplies these independent HIR path and text readers.
    try:
        import rv3_link_o_extended as temporary
        import rv3_link_o_reffields as fields
        import rv3_link_o_indexed as indexed
    except ModuleNotFoundError as error:
        if error.name not in ("rv3_link_o_extended", "rv3_link_o_reffields", "rv3_link_o_indexed"):
            raise
        return
    q = b.events[i]
    k = q["store"]["local"]
    if b.scratch(q["place"]["local"]):
        proof = temporary.source(b, i)
        if proof and proof[1] == a:
            c, _, text = proof
            step = only(temporary.start(b, i, c, a, text))
            if step:
                _, hits, _ = step
                if b.root(k):
                    if (len(hits) == 3 and (key := b.by_target[hits[2][0]].m.binding)
                            and key.body == b.body and key.local == k):
                        yield hits, [i, c.result], "named reference store from a temporary result"
                elif len(hits) == 2:
                    yield hits, [i, c.result], "private reference store from a temporary result"
    elif b.scratch(k):
        if any("index" in p for p in q["place"]["projection"]):
            proof = indexed.origin(b, i)
            if proof and proof[0] == a and indexed.single(b, i):
                _, checked, shape = proof
                # A shared reference may be stored inside the element,
                # even when the outer array is owned. Its own dereference
                # and inferred region must be verified by origin().
                if reference(b, i) != a and not (shape[3] and q["loan"] is None
                        and q["kind"] == "Shared" and q["place"]["projection"][-1] == "deref"):
                    return
                step = only(indexed.start(b, i, a, shape))
                if step:
                    hits, _, extra = step
                    yield hits, [i, *checked, *extra], "private reference store at a checked index"
        elif reference(b, i) == a and (proof := fields.access(b, i)):
            if proof[0] == a:
                yield from field(b, i, a, proof[1], fields)


def projected_stores(b):
    for i in b.kind["Borrow"]:
        e = b.events[i]
        if (b.rows[i]["rule"] or b.reasons[i] or not e["store"]["local"] or e["store"]["projection"]
                or only(b.peers(e["at"], LEND)) != i):
            continue
        k = e["store"]["local"]
        a = only(b.peers(e["at"], "Assignment", e["store"]))
        if (a is None or b.rows[a]["rule"] or b.reasons[a] or issued(b, a) != i
                or not b.root(k) and (not b.scratch(k) or only(b.defs[k]) != a)):
            continue
        w = b.events[a]
        bb = b.blocks[w["at"][0]]
        if (w["op"] != "Ref" or w["constant"] or w["input"] or w["aggregate"] or w["fields"]
                or w["successor"] or w["unsize_slice"] or w["repr"]["glue"] or b.v[k]["needs_drop"]
                or b.v[k]["guard_ref"] or b.v[k]["arg"] or bb["cleanup"] or not bb["real"]):
            continue
        x, y = b.site(i)["span"]
        if any(owner == b.owner and kind == "break" and a0 < x < y <= z
               for a0, z, _, _, owner, _, _, kind in b.d.hir["jump"]):
            continue
        hit = only(evidence(b, i, a))
        if hit:
            cites, via, reason = hit
            b.record([a], cites, reason, via=via)
