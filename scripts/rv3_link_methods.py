"""Explicit arguments of methods with an implicit two-phase receiver."""
from rv3_arguments import sole
from rv3_borrows import issue_store
from rv3_contact import on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_address import address_chain
from rv3_link_arguments import argument, components, receipt, writer
from rv3_link_issuance import paired, reference, subject
from rv3_link_nested import endpoint
from rv3_link_patterns import constructor
from rv3_link_phases import input_call, reservation
from rv3_observe import READS, only, quote
from rv3_products import element


def receiver(b, c, ordinal):
    if (not c.written or c.written[-1] != "method" or not c.block.get("method")
            or not (pos := c.written_position(ordinal)) or 1 not in c.args):
        return
    a = b.definition(c.args[1])
    if a is None:
        return
    i = only(j for j in b.kind["Reservation"] if issue_store(b, j) == a)
    phase = reservation(b, i) if i is not None else None
    if phase and phase.invoke.result == c.result and phase.move == c.args[1]:
        return pos, [*phase.cuts(), c.result]


def adjusted(b, i):
    """The same written position can take a reborrow of &v or of *r."""
    e = b.events[i]
    if e["kind"] != "Shared":
        return
    if not e["place"]["projection"]:
        if chain := address_chain(b, i, method=True):
            return (*chain, "&")
        return
    l = e["place"]["local"]
    if (e["place"]["projection"] != ["deref"] or not b.root(l)
            or not b.v[l]["immutable_ref"] or e["loan"] is not None):
        return
    a = reference(b, i)
    if (a is None or not b.events[a]["auto_ref"]
            or b.v[l]["ty"] != b.v[e["store"]["local"]]["ty"]):
        return
    j = sole(b, a, {"Move"})
    if j is None or not b.events[j]["move_out"] or not b.events[j]["copy_type"]:
        return
    c = input_call(b, a, j)
    if (c and tuple(c.block["end"]) in region_points(b.raw["inferred"].get(str(e["region"]), ""))
            and resolved_use(b, l, b.site(i)["span"], True)):
        return c, b.events[j]["ordinal"], (i, a, j), ""


def references(b, i):
    chain = adjusted(b, i)
    if not chain:
        return
    c, slot, steps, prefix = chain
    checked = receiver(b, c, slot)
    if not checked or checked[0][1] < 2:
        return
    (number, _), via = checked
    for t in b.participants[b.events[i]["place"]["local"]]:
        m = t.m
        if not on_site(b, c.result, m) or not (actor := subject(b, i, m)):
            continue
        name = f"argument {number} of {c.target()}"
        label = prefix + actor
        hit = paired(b, i, t, "[Aa]" + quote(name[1:] + " receives an immutable reborrow of " + label + "."),
                     "[Ii]" + quote("mmutable reborrow of " + label + " for " + name + "."))
        if hit:
            b.record(steps, [hit], "reference adjusted for explicit method argument", via=via)
            return


def variant(b, c, q, t, name):
    """Verify every field, including any C9 Copy operands."""
    if q.shape["kind"] != "enum" or not endpoint(b, c, t.m):
        return
    indices, hits = [], []
    for pos, j in q.operands.items():
        field = element(q.shape, pos, name)
        i = writer(b, j, q.members[pos])
        if i is None:
            k = b.definition(j)
            if (k is None or b.rows[k]["rule"] != "C9" or b.rows[j]["rule"] != "C9"
                    or not b.events[j]["copy_type"] or b.site(k)["span"] != q.members[pos]
                    or sole(b, k, READS) != j or b.events[k]["type"] != b.events[j]["type"]):
                return
            continue
        proof = field and components(b, t, i, j, field)
        if not proof or any(h in hits for h in proof[1]):
            return
        indices.extend(proof[0])
        hits.extend(proof[1])
    if hits:
        return indices, hits


def constructed(b, i, j, c):
    checked = receiver(b, c, b.events[j]["ordinal"])
    if not checked or checked[0] != (1, 1):
        return
    q = constructor(b, i)
    if not q or q.shape["kind"] != "enum" or not q.operands:
        return
    shape = q.shape["name"] + "(…)"
    name = c.target() + "’s argument"
    line = c.written[8]
    for t in b.lines[line]:
        m = t.m
        if (m.role != "fn" or m.line != m.end or not on_site(b, j, m) or not on_site(b, i, m)
                or c.written[6:8] not in b.d.tokens[m.handle]
                or only(x for x in b.d.hir["application"] if x[4] == b.owner and x[8] == line
                        and x[6:8] in b.d.tokens[m.handle]) != c.written):
            continue
        text = quote(c.target() + " receives " + shape + ".")
        hit = receipt(b, t, i, text, text)
        if not hit:
            continue
        result = variant(b, c, q, t, name)
        if result:
            steps, hits = result
            b.record([i, j, *steps], [hit, *hits], "constructed value in the sole written method argument",
                     via=checked[1], unbound="fn")
            return


def methods(b):
    for i in b.kind["Borrow"]:
        if not b.rows[i]["rule"] and not b.reasons[i]:
            references(b, i)
    for i in b.kind["Assignment"]:
        if not b.events[i].get("aggregate") or b.rows[i]["rule"] or b.reasons[i]:
            continue
        j = sole(b, i, READS)
        if j is not None and b.events[j]["op"] == "Call" and (c := argument(b, i, j)):
            constructed(b, i, j, c)
