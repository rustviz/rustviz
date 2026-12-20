"""Push a shared and a mutable reference from one indexed pair.

The two captions abbreviate the subscript. Resolve each written operand
and its own bounds check. Require an array of length one and the same
index in both. The two trailing fields must be distinct and supplied to
the stated tuple positions. Keep the actual push receiver separate.
"""
from rv3_borrows import erased, issued, mut_required
from rv3_contact import on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_phases import reservation
from rv3_link_reused_fields import read
from rv3_link_supplied_refs import moved, target
from rv3_observe import only
from rv3_paths import check_path, written_row
from rv3_receipts import inputs


def operand(b, i, n, pos, result, indexed):
    store = b.definition(n)
    if (store is None or not moved(b, store, n) or b.site(n) != b.site(i)
            or member(b, i, n) != tuple(b.site(store)["span"])):
        return
    j = issued(b, store)
    if j is None or reference(b, j) != store or b.events[store]["auto_ref"]:
        return
    q = b.events[j]
    p = q["place"]
    parts = p["projection"]
    if (q["loan"] is None or not same_loan(b, q) or not includes(b, j, result)
            or q["kind"] != ("Mut { kind: Default }" if pos else "Shared")
            or len(parts) != 3 or parts[0] != {"field": 0}
            or not isinstance(parts[1], dict) or set(parts[1]) != {"index"}
            or parts[2] != {"field": pos} or not indexed.single(b, j)):
        return
    proof = indexed.origin(b, j)
    if not proof or proof[0] != store:
        return
    _, checked, shape = proof
    use, root, indirect, behind, tail = shape
    if (root != 0 or indirect or behind or tail != pos or len(checked) != 5
            or not resolved_use(b, p["local"], list(use[:2]), True)):
        return
    const, cmp, test, *copies = (b.events[h] for h in checked)
    prefix = "&mut " if pos else "&"
    if (const["usize"] != 0 or cmp["usize"] != 1 or not test["move_out"] or not test["copy_type"]
            or any(v["k"] != "Copy" or not v["copy_type"] or v["place"] != const["place"] for v in copies)
            or b.d.source[slice(*b.site(j)["span"])].decode() != f"{prefix}{use[-1]}.0[0].{pos}"):
        return
    # The handle for pair.0 highlights the field token, not the name.
    token = use[1]+1, use[1]+2
    return j, store, shape, token, checked


def triggers(b, slot, line):
    row = [t for t in b.participants[slot] if t.m.line == line and not t.m.lane]
    dot, call = (only(t for t in row if t.m.role == role) for role in ("dot", "call"))
    if (not dot or not call or not dot.m.binding or dot.m.binding != call.m.binding
            or dot.m.handle != call.m.handle or dot.m.symbols != call.m.symbols):
        return
    for t in (dot, call):
        m = t.m
        if (not m.hit or m.end != line or m.endpoints != (m.handle, None)
                or (m.binding.body, m.binding.local, m.binding.name) != (b.body, slot, b.root(slot))):
            return
    return dot, call


def argument(b, ph, i, sent, indexed):
    c = ph.invoke
    w = b.events[i]
    slots = inputs(b, i)
    if (w["aggregate"] != dict(kind="tuple", arity=2, constants=[]) or not slots
            or not moved(b, i, sent) or b.definition(sent) != i or w["successor"] or w["auto_ref"]
            or b.site(i)["lowering"] or c.block["arguments"][1]["macros"]
            or c.block["arguments"][1]["callsite"] != b.site(i)["span"]
            or b.events[sent]["copy_type"] or b.events[sent]["ordinal"] != 2
            or b.site(sent) != c.site or only(target(b, i, sent)) != "push’s argument"):
        return
    parts = [operand(b, i, slots[pos], pos, c.result, indexed) for pos in range(2)]
    if not all(parts):
        return
    (a, x, left, ltok, lc), (z, y, right, rtok, rc) = parts
    src = b.events[a]["place"]["local"]
    if (src != b.events[z]["place"]["local"] or ltok == rtok or left[0][5:] != right[0][5:]
            or not path_to(b, ph.reserve, a) or not path_to(b, a, z)
            or b.events[a]["region"] == b.events[z]["region"] or b.events[a]["loan"] == b.events[z]["loan"]
            or erased(w["type"]) != f"({erased(b.events[x]['type'])}, {erased(b.events[y]['type'])})"):
        return
    line = written_row(b, i)
    pair = triggers(b, src, line)
    if not pair:
        return
    hits = []
    ids = [i, slots[0], slots[1], sent]
    for t in pair:
        m = t.m
        first, second = indexed.denotation(b, a, m, left), indexed.denotation(b, z, m, right)
        if (not first or not second or not {ltok, rtok} <= b.d.tokens.get(m.handle, set())
                or not mut_required(b, m, b.events[z]["place"])
                or not all(on_site(b, j, m) and check_path(b, j, m, "") for j in (a, z, *ids))):
            return
        hit = read(t, "",
                   [f"The immutable borrow of {first} starts here.",
                    f"This provides an immutable reference to {first} for the first field of push’s argument.",
                    f"The mutable borrow of {second} starts here.",
                    f"This provides a mutable reference to {second} for the second field of push’s argument."],
                   [f"{first} borrowed (immutable).",
                    f"an immutable reference to {first} supplies the first field of push’s argument.",
                    f"{second} borrowed (mutable).",
                    f"a mutable reference to {second} supplies the second field of push’s argument."])
        if not hit:
            return
        hits.append(hit)
    return ids, hits, [*lc, a, x, *rc, z, y]


def receiver(b, ph, ty):
    q = b.events[ph.reserve]
    p = q["place"]
    slot = p["local"]
    name = b.root(slot)
    c = ph.invoke
    pair = triggers(b, slot, written_row(b, ph.reserve))
    if (not pair or not name or not same_loan(b, q) or p["projection"] or q["fields"]
            or b.v[slot]["ty"] != f"std::vec::Vec<{ty}>" or not mut_required(b, pair[0].m, p)
            or not c.block["checked"] or c.block["checked_targets"] != c.block["targets"]
            or not b.events[c.result]["unit"] or ph.end is None
            or erased(b.events[ph.store]["type"]) != "&mut " + b.v[slot]["ty"]
            or b.events[ph.store]["fields"] or b.events[ph.store]["unsize_slice"]
            or b.events[ph.move]["fields"] or b.site(ph.move) != c.site):
        return
    for t in pair:
        m = t.m
        if (subject(b, ph.reserve, m, roles=("dot", "call")) != name
                or not all(check_path(b, j, m, "") and on_site(b, j, m) for j in (ph.reserve, c.result))
                or not {tuple(b.site(ph.reserve)["span"]), (m.binding.start, m.binding.stop)}
                <= b.d.tokens.get(m.handle, set())):
            return
    dot = read(pair[0], "", [f"push borrows {name} mutably (requires mut on {name}) until the call returns."],
               [f"Mutable borrow of {name} for push (requires mut on {name}) until return."])
    glyph = read(pair[1], "", [f"push borrows {name} mutably."], [f"Mutable borrow of {name} for push."])
    if dot and glyph:
        return [dot, glyph]


def pushed_pairs(b):
    try:
        import rv3_link_o_indexed as indexed
    except ModuleNotFoundError as error:
        if error.name == "rv3_link_o_indexed":
            return
        raise
    for j in b.kind["Reservation"]:
        ph = reservation(b, j)
        if not ph or not ph.method():
            continue
        c = ph.invoke
        if c.block["callee"] != "std::vec::Vec::<T, A>::push" or set(c.args) != {1, 2}:
            continue
        sent = c.args[2]
        i = b.definition(sent)
        if i is None or b.events[i]["k"] != "Assignment" or not b.events[i].get("aggregate"):
            continue
        proof = argument(b, ph, i, sent, indexed)
        if proof and (dest := receiver(b, ph, erased(b.events[i]["type"]))):
            ids, refs, via = proof
            record(b, ids, [*refs, *dest], "two indexed fields supplied as one pair to push",
                   [*via, *ph.cuts(), c.result, ph.end])
