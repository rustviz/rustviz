"""Calls that construct an input to the implicit IntoIterator."""
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import qualifier, resolved_use
from rv3_inventory import loc
from rv3_link_iterators import iterator
from rv3_observe import only
from rv3_paths import loop_result, outcomes
from rv3_transfers import noncopy


def vector_inputs(b):
    """The acquisition dot names the actual vector taken by the loop."""
    from rv3_arguments import sole
    from rv3_borrows import macro_call
    from rv3_contact import on_site
    from rv3_link_payloads import agreement
    from rv3_observe import quote

    if not b.raw.get("vec_storage"):
        return
    for body, local in b.d.iterators:
        if (body != b.body or not (it := iterator(b, local))
                or not (consume := call(b, it.into))):
            continue
        n = consume.args[1]
        if b.rows[n]["rule"] or b.reasons[n] or not noncopy(b.events[n]):
            continue
        j = b.definition(n)
        if (j is None or b.rows[j]["rule"] or b.reasons[j]
                or b.events[j]["k"] != "CallResult" or not (builder := call(b, j))):
            continue
        # rustc_events emits vec_storage only for the diagnostic builder
        # under the standard macro. Check the actual consumed local, too.
        x, y = b.events[j], b.events[n]
        l = x["place"]["local"]
        mac = macro_call(b, j)
        if (not only(v for v in b.raw["vec_storage"] if v["at"] == x["at"])
                or builder.result != j or builder.block.get("callee") != "std::boxed::box_assume_init_into_vec_unsafe"
                or not mac or mac[1] != "vec" or list(mac[2]) != consume.site["span"]
                or b.d.source[mac[2][0]:mac[2][1]].split(b"!", 1)[0].split(b"::")[-1].strip() != b"vec"
                or not it.loop[0] < mac[2][0] < mac[2][1] < it.loop[1]
                or x["place"] != y["place"] or x["place"]["projection"]
                or x["type"] != y["type"] or erased(x["type"]) != b.v[l]["ty"]
                or not b.v[l]["ty"].startswith("std::vec::Vec<")
                or x["repr"] != y["repr"] or b.v[l]["copy_type"] or not b.v[l]["needs_drop"]
                or x["successor"] != [y["at"][0], 0] or sole(b, j) != n):
            continue
        # A preceding for can dominate a later setup with its final
        # None test. It is not a condition on this new acquisition.
        guarded = any(case[:2] != ("variant", "None") or loop_result(b, case) is None
                      for case in outcomes(b, b.events[it.into]["at"][0]))
        hits = []
        for t in b.target:
            m = t.m
            if (m.role != "dot" or m.endpoints != (m.handle, None)
                    or m.line != m.end or m.line != it.loop[2] or not on_site(b, it.into, m)):
                continue
            key = b.d.temp_bindings.get(m.handle)
            if (not key or (key.body, key.local) != (b.body, local)
                    or m.binding and m.binding != key or b.binding(m, m.handle) != key):
                continue
            hit = t.match([quote("Rust moves the Vec that vec! creates into the for loop."),
                           quote("The loop gets its items from this iterator.")],
                          ["[Mm]" + quote("ove from the vec! result to the for loop."),
                           quote("The loop receives its iterator.")],
                          context=qualifier(b, it.into, distinguish=guarded))
            cue = agreement(t, hit)
            if cue is not None and cue != "On this path, " and hit[1:] == ([0, 2], [0, 2]):
                hits.append(hit)
        if picked := only(hits):
            b.record([j, n], [picked], "vec! result moved into the loop", via=it.via)


def incoming_results(b, n, writers):
    """Cut every history of a move at a normal call return into its slot."""
    e = b.events[n]
    work = [tuple(e["at"])]
    start = {tuple(b.events[j]["at"]): j for j in writers}
    seen, found = set(), set()
    while work:
        k, pos = pt = work.pop()
        if pt in seen or not b.blocks[k]["real"] or b.blocks[k]["cleanup"]:
            return False
        seen.add(pt)
        prev = [(k, pos-1)] if pos else b.pred.get(pt)
        if not prev or pt == (0, 0):
            return False
        for before in prev:
            bb = b.blocks[before[0]]
            if not pos and (k in bb.get("invalid", ()) or
                    [x for x in bb["targets"] if not b.blocks[x[0]]["cleanup"]] != [[k, 0]]):
                return False
            if before in start:
                j = start[before]
                if b.events[j]["successor"] != list(pt):
                    return False
                found.add(j)
                continue
            if any(b.events[q]["place"]["local"] == e["place"]["local"]
                   for q in b.at.get(loc(before), ())):
                return False
            work.append(before)
    return found == set(writers)


def selected_result(b, j, n):
    from rv3_contact import anchors, on_site
    from rv3_lending import issue_store, receiver_chain
    from rv3_link_payloads import agreement
    from rv3_observe import quote

    x, y = b.events[j], b.events[n]
    c = call(b, j)
    if (not c or c.result != j or c.block.get("callee") != "core::slice::<impl [T]>::iter"
            or not c.written or c.written[-2:] != (1, "method")
            or c.target() != c.function or c.site["lowering"] or c.site["macros"]
            or x["place"] != y["place"] or x["type"] != y["type"] or x["repr"] != y["repr"]
            or not (arg := c.argument(0))):
        return
    lo, hi = b.site(n)["span"]
    if not lo < c.written[0] < c.written[1] < hi:
        return
    path = only(outcomes(b, x["at"][0]))
    if not path or path[0] != "bool":
        return
    hits = []
    for i in b.kind["Borrow"]:
        loan = b.events[i]
        l = loan["place"]["local"]
        if (loan["kind"] != "Shared" or loan["place"]["projection"] or not b.v[l]["user"]
                or not resolved_use(b, l, list(arg[:2]), True)
                or (store := issue_store(b, i)) is None):
            continue
        link = receiver_chain(b, i, store)
        if not link or link[0].result != j or link[1] != 1:
            continue
        for t, name in anchors(b, l, ("call",)):
            m = t.m
            if (m.endpoints != (m.handle, None) or m.line != m.end
                    or arg[:2] not in b.d.tokens.get(m.handle, ())
                    or not on_site(b, i, m) or not on_site(b, j, m)):
                continue
            hit = t.match([quote(f"iter borrows {name} immutably."),
                           quote("The result of iter moves to the for loop.")],
                          [quote(f"immutable borrow of {name} for iter."),
                           quote("Move from iter’s result to the for loop.")],
                          context=qualifier(b, j, distinguish=True))
            cue = agreement(t, hit)
            if cue and cue != "On this path, " and hit[1:] == ([0, 2], [0, 2]):
                hits.append((path, hit, link[2]))
    return only(hits)


def branch_inputs(b):
    from rv3_arguments import sole

    for j in b.kind["CallResult"]:
        if b.events[j].get("callee") != "std::iter::IntoIterator::into_iter":
            continue
        c = call(b, j)
        if (not c or c.result != j or c.block.get("lang") != "IntoIterator"
                or set(c.args) != {1} or c.site["lowering"] != ["Desugaring(ForLoop)"]
                or c.site["macros"] or not only(x for x in b.d.hir["cycle"]
                    if x[4] == b.owner and x[:2] == tuple(c.site["callsite"]))):
            continue
        n = c.args[1]
        x = b.events[n]
        l = x["place"]["local"]
        writes = b.defs[l]
        if (not noncopy(x) or not b.scratch(l) or x["place"]["projection"]
                or b.v[l]["copy_type"] or erased(x["type"]) != b.v[l]["ty"]
                or b.users[l] != [n] or len(writes) != 2
                or any(b.rows[k]["rule"] or b.reasons[k] for k in [*writes, n])
                or any(b.events[k]["k"] != "CallResult" for k in writes)
                or not incoming_results(b, n, writes)):
            continue
        moved = sole(b, j)
        if (moved is None or not noncopy(b.events[moved])
                or b.events[moved]["op"] != "Use" or b.site(moved) != c.site):
            continue
        a, z = (selected_result(b, k, n) for k in writes)
        if (a and z and a[0][2] == z[0][2] and a[0][1] != z[0][1]
                and a[0][3] != z[0][3] and a[1][0] != z[1][0]):
            b.record([*writes, n], [a[1], z[1]], "selected iter result reaches the for loop",
                     via=[*a[2], *z[2], j, moved])
