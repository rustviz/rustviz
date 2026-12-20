"""An address of a call result, or a field of it, enters a product.

Require the result arrow and borrow start on the producing temporary.
Follow the exact reference through an optional private adjustment to
the named initializer field, including an intervening one-field owner.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_contact import column
from rv3_link_branch_products import condition, record
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, delivery, initializer
from rv3_link_updates import dot
from rv3_members import position
from rv3_observe import only


def slot(b, n):
    e = b.events[n]
    i = only(b.peers(e["at"], "Assignment"))
    a = b.definition(n)
    if (i is None or a is None or e["k"] != "Move" or e["op"] != "Aggregate"
            or not e["move_out"] or e["fields"] or sole(b, a) != n or not path_to(b, a, n)
            or b.site(n) != b.site(i) or b.site(a)["macros"]
            or b.site(a)["callsite"] != b.site(a)["span"] or member(b, i, n) != tuple(b.site(a)["span"])
            or b.events[a]["place"] != e["place"] or b.events[a]["type"] != e["type"]
            or b.v[e["place"]["local"]]["copy_type"] != e["copy_type"]):
        return
    w = b.events[i]
    shape = w["aggregate"]
    if (w["fields"] or w["unsize_slice"] or w["successor"] is not None
            or shape["kind"] == "struct" and (shape["variant"] or shape["adt"] != shape["name"])
            or shape["kind"] == "enum" and (shape["adt"], shape["name"], shape["variant"], shape["arity"])
            != ("Option", "Some", 1, 1)):
        return
    return i, a


def address(b, a, n):
    j = issued(b, a)
    if (j is None or reference(b, j) != a or b.site(j) != b.site(a) or not includes(b, j, n)
            or b.events[j]["k"] != "Borrow" or not same_loan(b, b.events[j])):
        return
    q = b.events[j]
    if q["kind"] != ("Shared" if b.events[n]["copy_type"] else "Mut { kind: Default }"):
        return
    if q["place"]["projection"] != ["deref"]:
        return j, a, []
    # Only a transparent adjustment to a reference of the identical
    # type and mutability. Do not use this to credit its own issue.
    l = q["place"]["local"]
    first = only(b.defs[l])
    if (first is None or not b.scratch(l) or not b.events[a]["auto_ref"] or q["fields"]
            or b.site(first) != b.site(a) or sole(b, first) != j or not path_to(b, first, j)
            or b.v[l]["ty"] != erased(b.events[a]["type"])
            or any(b.rows[v]["rule"] != "C8" for v in (j, a))):
        return
    u = issued(b, first)
    if (u is not None and b.events[u]["kind"] == q["kind"] and b.events[u]["region"] != q["region"]
            and same_loan(b, b.events[u]) and reference(b, u) == first and includes(b, u, n)
            and b.events[u]["k"] == "Borrow"):
        return u, first, [j, a]


def received(b, root, path, u, cue, src):
    tail = "an immutable reference" if b.events[u]["kind"] == "Shared" else "a mutable reference"
    l = b.events[root]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (not dot(b, root, m) or not dot(b, u, m) or not anchored(b, m)
                or not m.binding or m.binding.body != b.body or m.binding.local != l
                or not (h := initializer(b, root, m.binding)) or not condition(b, u, m, cue)
                or not all(condition(b, i, m, cue) for i, _ in path)):
            continue
        goal = position(b, root, path, m)
        if len(path) == 2 and all(b.events[i]["aggregate"]["kind"] == "enum" for i, _ in path):
            # Each edge is a unary Some in slot(). Verify both
            # payload types before composing the two visible names.
            label = column(b, l, m)
            inner = b.events[path[1][0]]
            if (not label or erased(b.events[root]["type"]) != "std::option::Option<" + erased(inner["type"]) + ">"
                    or not inner["type"].startswith("std::option::Option<")):
                continue
            goal = "the Some payload of the Some payload of " + label
        label, _, suffix = m.symbols[0].partition(".")
        shown = label.partition("@")[0] + ("." + suffix if suffix else "")
        if not goal or m.symbols[1] or shown != m.column:
            continue
        proof = delivery(b, root, t, cue, goal, src, tail, h)
        if proof:
            yield proof[0]


def temporary_fields(b):
    try:
        import rv3_link_o_extended as temporary
    except ModuleNotFoundError as error:
        if error.name != "rv3_link_o_extended":
            raise
        return
    for n in b.kind["Move"]:
        if b.reasons[n] or b.rows[n]["rule"] or b.events[n]["op"] != "Aggregate" or not (edge := slot(b, n)):
            continue
        i, a = edge
        if not (addr := address(b, a, n)):
            continue
        u, stage, via = addr
        source = temporary.source(b, u)
        if not source or source[1] != stage:
            continue
        c, _, src = source
        start = only(temporary.start(b, u, *source))
        if not start or len(start[1]) != 2:
            continue
        t, refs, _ = start
        cue = agreement(t, refs[0])
        if cue in (None, "On this path, "):
            continue
        ids = [n]
        path = [(i, b.events[n]["ordinal"])]
        root = i
        if not b.root(b.events[i]["place"]["local"]):
            j = sole(b, i, {"Move"})
            outer = slot(b, j) if j is not None else None
            if (not outer or outer[1] != i or b.events[i]["aggregate"]["arity"] != 1
                    or not includes(b, u, j)):
                continue
            root = outer[0]
            path.insert(0, (root, b.events[j]["ordinal"]))
            ids.extend([i, j])
        if hit := only(received(b, root, path, u, cue, src)):
            record(b, ids, [*refs, *hit], "reference from a temporary result supplied to a field",
                   [root, u, stage, c.result, *via])
