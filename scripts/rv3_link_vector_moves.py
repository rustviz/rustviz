"""A moved operand supplied to a particular vec! expansion.

The outer Vec may have no name. Require both the loss and the complete
destination inside the macro on the source dot. A repeated initializer
is passed once to from_elem, not to an array slot.
"""
from rv3_arguments import sole
from rv3_borrows import erased, macro_call
from rv3_calls import call
from rv3_contact import anchors, lane, resolved_use
from rv3_link_branch_products import continues, record
from rv3_link_payloads import agreement
from rv3_link_conditional_moves import later_question, losses
from rv3_link_offers import member
from rv3_link_tuple_payloads import transfer
from rv3_observe import only, quote
from rv3_products import element
from rv3_receipts import inputs
from rv3_transfers import noncopy
from rv3_vectors import elements


def source(b, n, m, key):
    # The SVG doesn't wrap identifiers inside vec! in token elements.
    # Resolve that exact HIR argument back to the column's definition.
    span = b.site(n)["span"]
    k = (key.start, key.stop)
    if (k not in b.d.tokens.get(m.handle, ()) or b.source(n) != key.name
            or not resolved_use(b, key.local, span, True)
            or not only(d for d in b.d.hir["definition"] if d[4] == b.owner
                        and d[:2] == k and d[-1] == key.name)):
        return
    debug = only(q for q in b.v[key.local]["names"] if q["place"] == b.events[n]["place"])
    edit = only(h for h in b.d.hir["editable"] if h[:2] == k)
    if (not edit or not debug or debug["name"] != key.name or debug["source"]["macros"]
            or debug["source"]["span"] != debug["source"]["callsite"]
            or b.v[key.local]["needs_drop"] != b.events[n]["repr"]["glue"]):
        return
    a, z = debug["source"]["span"]
    if z == key.stop and (a == key.start or edit[4] and b.d.source[a:key.start].strip() == b"mut"):
        return bool(edit[4])


def supplied(b, w, goal):
    for read, t, name, cue, loss in losses(b, w, source):
        note = t.match("[Tt]" + quote(f"his provides the value moved from {name} for {goal}."),
                       "[Tt]" + quote(f"he value moved from {name} supplies {goal}."))
        if (continues(t, note, cue) and continues(t, loss, cue)
                and all(a + d == z or z + 1 == a
                        for (a, d), (z, _) in zip(loss[1:], note[1:], strict=True))):
            yield read, [loss, note]


def prepared(b, n, span, goal, via):
    """A later ? can prevent the final consumption of this input.

    In that case link only the original move and temporary assignment.
    """
    w = b.definition(n)
    if w is None or w in via or sole(b, w) != n:
        return
    a = b.events[w]
    e = b.events[n]
    if (a["k"] != "Assignment" or a["op"] != "Use" or a["place"] != e["place"]
            or a["type"] != e["type"] or erased(e["type"]) != b.v[e["place"]["local"]]["ty"]
            or b.v[e["place"]["local"]]["copy_type"] or b.site(w)["span"] != list(span)
            or not later_question(b, n, b.site(n)["callsite"], w)):
        return
    proof = only(supplied(b, w, goal))
    if proof:
        record(b, [proof[0], w], proof[1], "vec! input moved before a later question mark", [n, *via])


def closing_receipt(b, n, via, refs):
    """Check the separate receipt at the end of a multiline let.

    Same-line named destinations belong to vector_inputs, which checks
    every field. A source note cannot replace a damaged destination.
    """
    j = via[-1]
    place = b.events[j]["place"]
    local = place["local"]
    if place["projection"] or len(via) not in (2, 4):
        return
    span = tuple(b.site(j)["callsite"])
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == span)
    if not init or init[2] >= init[3] or init[3] != init[9]:
        return
    src = b.by_target[refs[0][0]]
    if agreement(src, refs[0]) != "":
        return
    index = b.events[n if len(via) == 2 else via[1]]["ordinal"]
    for t, name in anchors(b, local):
        m = t.m
        key = m.binding
        if (m.endpoints != (m.handle, None) or not m.line == m.end == init[3]
                or m.lane or not lane(b, j, m) or b.d.decls.get(key) != init[6:10]
                or not init[10] <= key.start < key.stop <= init[11]
                or (key.start, key.stop) not in b.d.tokens[m.handle]):
            continue
        dest = f"{name}[{index}]"
        ex = br = dest
        if len(via) == 4:
            shape = b.events[via[0]]["aggregate"]
            if shape["kind"] != "enum" or shape["arity"] != 1 or shape["constants"]:
                continue
            ex = f"The {shape['name']} payload of {dest}"
            br = f"the {shape['name']} payload of {dest}"
        what = "the value moved from " + src.m.column
        hit = t.match(quote(f"{ex} receives {what}."), quote(f"Store {what} in {br}."))
        if agreement(t, hit) == "":
            yield hit


def delivered(b, n, span, goal, via):
    e = b.events[n]
    if not noncopy(e) or e["fields"] or not b.scratch(e["place"]["local"]):
        return
    w = transfer(b, n, span)
    if w is None:
        prepared(b, n, span, goal, via)
        return
    if b.events[w]["k"] != "Assignment" or w in via:
        return
    if b.events[w]["op"] == "Use":
        proof = only(supplied(b, w, goal))
        if not proof:
            return
        refs = proof[1]
        local = b.events[via[-1]]["place"]["local"]
        # The source captions remain the witnesses at the moved operand.
        # Require agreement with the separate final binding if named.
        if (local and not b.scratch(local) and b.events[via[-1]]["callee"] != "std::vec::from_elem"
                and not only(closing_receipt(b, n, via, refs))):
            return
        if record(b, [proof[0], w, n], refs, "whole move supplied to vec!", via):
            return [proof[0], w, n], refs
        return
    s = b.events[w].get("aggregate")
    if (not s or s["kind"] not in ("struct", "tuple", "enum")
            or s["kind"] == "struct" and (s["name"] != s["adt"] or s["variant"] != 0)):
        return
    ops = inputs(b, w)
    if not ops:
        return
    receipts = []
    for pos, item in ops.items():
        slot = member(b, w, item)
        field = element(s, pos, goal) if slot else None
        if slot and field and b.site(item) == b.site(w):
            receipts.append(delivered(b, item, slot, field, [w, n, *via]))
    if len(receipts) == s["arity"] == 1 and not s["constants"] and receipts[0]:
        ids, refs = receipts[0]
        if record(b, [w, n], refs, "complete single-field element supplied to vec!", [*ids, *via]):
            return [w, n, *ids], refs


def repeat(b, c, mac):
    j = c.result
    app = only(h for h in b.d.hir["application"] if h[4] == b.owner and h[:2] == mac[2]
               and h[6:8] == mac[2] and h[-2:] == (2, "call"))
    if (not app or b.events[j]["arity"] != 2 or 1 not in c.args or len(c.block["arguments"]) != 2):
        return
    args = sorted(h for h in b.d.hir["argument"] if h[4:6] == app[4:6])
    if (len(args) != 2 or not app[0] < args[0][0] < args[0][1] < args[1][0] < args[1][1] < app[1]
            or any(h[6] != idx or a["callsite"] != list(h[:2])
                   for idx, (h, a) in enumerate(zip(args, c.block["arguments"], strict=True)))):
        return
    n = c.args[1]
    ty = erased(b.events[n]["type"])
    if (erased(b.events[j]["type"]) == f"std::vec::Vec<{ty}>" and b.site(n) == b.site(j)
            and c.block["arguments"][0]["span"] == list(args[0][:2])):
        delivered(b, n, args[0][:2], "the repeated value in vec!", [j])


def vector_moves(b):
    for j in b.kind["CallResult"]:
        mac = macro_call(b, j)
        if not mac or mac[1] != "vec":
            continue
        c = call(b, j)
        if not c or c.result != j:
            continue
        if b.events[j]["callee"] == "std::vec::from_elem":
            repeat(b, c, mac)
            continue
        if b.events[j]["callee"] != "std::boxed::box_assume_init_into_vec_unsafe":
            continue
        product = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner
                       and h[:2] == mac[2] and h[6] == "array")
        if not product:
            continue
        parts = sorted(h for h in b.d.hir["member_expr"] if h[4:6] == product[4:6])
        if (len(parts) != product[7] or any(h[6] != i or h[0] <= (parts[i-1][1] if i else product[0])
                                            for i, h in enumerate(parts))):
            continue
        for array, pos, n, w, span in elements(b, c):
            if (b.site(n) == b.site(array) and b.events[n]["ordinal"] == pos
                    and b.events[n]["op"] == "Aggregate" and b.site(array)["macros"] == b.site(j)["macros"]):
                delivered(b, n, span, f"element {pos} of the new vector", [array, j])
