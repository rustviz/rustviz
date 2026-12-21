"""References supplied at a particular written vec! index.

The macro does not have a token link on each operand. Resolve the HIR
use in the exact member, the loan and the column of its definition.
Require the supply after the start on that column, including the same
branch condition in both styles.
"""
from rv3_borrows import erased, issued, macro_call, mut_required
from rv3_calls import call
from rv3_contact import anchors, on_site
from rv3_link_branch_products import condition
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject
from rv3_link_nested import producer
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, clause
from rv3_link_supplied_refs import input_store, moved
from rv3_link_updates import dot
from rv3_link_vector_results import local
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_vectors import elements


def route(b, n, a, span):
    w = b.events[a]
    if (w.get("op") != "Ref" or not moved(b, a, n) or b.site(a)["macros"]
            or tuple(b.site(a)["span"]) != span or b.site(a)["span"] != b.site(a)["callsite"]):
        return
    data = input_store(b, n, a, n)
    if data:
        return data
    i = issued(b, a)
    if (i is None or reference(b, i) != a or b.site(i) != b.site(a)
            or not same_loan(b, b.events[i]) or not includes(b, i, n)):
        return
    q = b.events[i]
    p = q["place"]
    l = p["local"]
    if not b.root(l) or b.v[l]["guard_ref"] or q["loan"] is None or q["k"] != "Borrow":
        return
    if p["projection"] == ["deref"] and not q["fields"]:
        if (q["kind"] == "Mut { kind: Default }" and w["auto_ref"] and not b.events[n]["copy_type"]
                and b.v[l]["ty"] == b.v[w["place"]["local"]]["ty"]):
            return i, a, i
    if (len(q["fields"]) == len(p["projection"]) == 1 and isinstance(p["projection"][0], dict)
            and not w["auto_ref"] and q["kind"] == "Shared" and b.events[n]["copy_type"]
            and only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == span)):
        return i, a, i


def sentences(b, t, cue, src, j, idx, name):
    q = b.events[src]
    shared = q["kind"] == "Shared"
    what = "immutable" if shared else "mutable"
    req = not shared and mut_required(b, t.m, q["place"])
    ex = f" (requires mut on {name})" if req else ""
    br = f", requires mut on {name}" if req else ""
    start = clause(t, cue, "[Tt]" + quote(f"he {what} borrow of {name} starts here{ex}."),
                   quote(f"{name} borrowed ({what}{br})."))
    if not start:
        return
    goal = f"element {idx} of the new vector."
    if src == j:
        text = ("an" if shared else "a") + f" {what} reference to {name}"
        note = clause(t, cue, "[Tt]" + quote(f"his provides {text} for {goal}"),
                      "[Aa]" + quote(f"{text[1:]} supplies {goal}"))
    else:
        how = "immutably" if shared else "mutably"
        label = "[Ii]mmutable" if shared else "[Mm]utable"
        note = clause(t, cue, quote(f"Rust reborrows {name} {how} for {goal}"),
                      label + quote(f" reborrow of {name} for vector element {idx}."))
    if note and all(start[s][0] < note[s][0] for s in (1, 2)):
        return [start, note]


def named(b, k, idx, label, cue, src):
    """A source caption cannot replace a damaged destination slot.

    For a delayed result check both the preparation and the line of
    the closing let. Same-line receipts belong to vector_inputs.
    """
    w = b.events[k]
    l = w["place"]["local"]
    if (not b.root(l) or b.v[l]["ty"] != erased(w["type"]) or b.v[l]["guard_ref"]
            or w["place"]["projection"] or b.v[l]["copy_type"]):
        return
    mac = macro_call(b, k)
    x, z = mac[2]
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[0] <= x < z <= h[1]
                and list(h[10:12]) == b.v[l]["source"]["span"])
    if not init:
        return
    shared = b.events[src]["kind"] == "Shared"
    if init[:2] == mac[2]:
        now = local(b, k, mac)
        if not now or not shared or not label.startswith("*") or now[2] != cue:
            return
        t, quotes, _, dst, _ = now
        item = f"{dst}[{idx}]"
        noun = quote(f"an immutable reborrow through {label[1:]}.")
        hit = clause(t, cue, quote(item + " now holds ") + noun, quote(item + " gets ") + noun)
        if hit:
            yield [*quotes, hit]
        return
    row = only(row for row, phys in b.d.physical.items() if phys == init[9])
    if not row or init[9] != init[3] or init[9] <= written_row(b, k):
        return
    article = "an immutable" if shared else "a mutable"
    noun = article + " reference to " + label
    for t, dst in anchors(b, l):
        m = t.m
        key = m.binding
        if (not dot(b, k, m) or not anchored(b, m) or m.line != written_row(b, k)
                or not condition(b, k, m, cue) or b.d.decls.get(key) != init[6:10]
                or not init[10] <= key.start < key.stop <= init[11]):
            continue
        item = f"{dst}[{idx}]."
        part = clause(t, cue, "[Tt]" + quote(f"his prepares {noun} for {item}"),
                      "[Aa]" + quote(f"{noun[1:]} prepared for {item}"))
        tail = f" once the let ends on L{row}."
        end = clause(t, cue, quote(f"{dst} owns the Vec that vec! creates" + tail),
                     quote(f"{dst} owns the vec! result" + tail))
        if part and end and all(part[h][0] + 1 == end[h][0] for h in (1, 2)):
            yield [part, end]


def field_key(b, m, field):
    """Link the member header to the field in the root's initializer."""
    key = m.binding
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and b.d.decls.get(key) == h[6:10] and h[10] <= key.start < key.stop <= h[11])
    if not init:
        return
    prod = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner
                and h[:2] == init[:2] and h[6] == "struct")
    member = prod and only(h for h in b.d.hir["member_expr"] if h[4:6] == prod[4:6] and h[6] == field)
    return member and only((x, z) for x, z in b.d.tokens[m.handle] if prod[0] < x < z < member[0]
                           and b.d.source[x:z] == field.encode() and b.d.source[z:member[0]].strip() == b":")


def supply(b, maker, n, src, j, idx):
    l = b.events[src]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (not dot(b, src, m) or not on_site(b, n, m) or not on_site(b, maker, m)
                or not anchored(b, m) or m.symbols[0].partition("@")[0] != m.column
                or m.line != written_row(b, n) or m.line != written_row(b, src)):
            continue
        name = subject(b, src, m)
        if not name or not t.words[0]:
            continue
        fields = b.events[src]["fields"]
        if fields and not field_key(b, m, str(fields[0])):
            continue
        cue = t.words[0][0][0]
        if cue == "On this path, " or not all(condition(b, z, m, cue) for z in (src, n, maker)):
            continue
        x, y = b.site(src)["span"]
        if not cue and any(owner == b.owner and leg[0] <= x < y <= leg[1]
                           for (owner, _), leg in b.d.legs.items()):
            continue
        hits = sentences(b, t, cue, src, j, idx, name)
        if not hits and src != j:
            from rv3_link_vector_holds import holding
            pair = holding(b, t, maker, idx, src, j)
            if pair:
                hits = [pair]
        if not hits:
            continue
        if b.scratch(b.events[maker]["place"]["local"]):
            yield hits, False
        elif dest := only(named(b, maker, idx, name, cue, src)):
            yield hits + dest, True


def vector_refs(b):
    for k in b.kind["CallResult"]:
        if b.events[k].get("callee") != "std::boxed::box_assume_init_into_vec_unsafe":
            continue
        c = call(b, k)
        if not c or c.result != k or producer(b, c) != "vec!":
            continue
        mac = macro_call(b, k)
        if not mac or not b.d.source[slice(*mac[2])].startswith(b"vec!"):
            continue
        for stage, idx, n, a, span in elements(b, c):
            if (b.rows[n]["rule"] or b.reasons[n] or b.site(n) != b.site(stage)
                    or b.events[n]["ordinal"] != idx or b.events[n]["op"] != "Aggregate"
                    or not path_to(b, stage, k)):
                continue
            data = route(b, n, a, span)
            if not data:
                continue
            src, first, j = data
            proof = only(supply(b, k, n, src, j, idx))
            if proof:
                via = list(dict.fromkeys([src, j, a, stage, k]))
                refs, received = proof
                ids = [first, n]
                if received and b.events[stage]["aggregate"]["arity"] == 1:
                    ids.append(k)
                b.record(ids, refs, "reference supplied to a vector element",
                         via=[q for q in via if q not in ids])
