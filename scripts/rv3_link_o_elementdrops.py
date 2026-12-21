"""Replacing the element selected by an overloaded index.

Rustc does not track initialization of a place behind the temporary
&mut. Follow IndexMut into the retained destructor, its immediate
normal store and the receiver loan end. The receipt belongs to the
receiver dot and identifies the particular index expression.
"""
from rv3_borrows import edge_matches, erased
from rv3_contact import on_site, qualifier, resolved_use
from rv3_destruction import verify_retained
from rv3_link_call_ends import continuous
from rv3_link_index import subscript
from rv3_link_issuance import subject
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import typed
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_overwrites import same_place
from rv3_paths import check_path, outcomes
from rv3_transfers import noncopy, using
from rv3_writes import written


def retained(b, n, k):
    e, run = b.events[n], b.events[k]
    p = e["place"]
    bb = b.blocks[e["at"][0]]
    if (e["tracked"] or e["drop_live"] or not e["glue"] or e["glue_paths"] != [p]
            or e["initialized"] or e["absent"] or e["drop_origins"] or e["arrivals"]
            or not bb["real"] or not bb["checked"] or bb["cleanup"] or bb["end"] != e["at"]
            or bb["targets"] != bb["checked_targets"]
            or [t for t in bb["targets"] if not b.blocks[t[0]]["cleanup"]] != [e["normal"]]
            or run["place"] != p or run["fields"] or run["pointer"] or run["saved"]
            or run["guard"] or run["variant_gate"] or b.site(n) != b.site(k)
            or b.rows[n]["lane"] != "normal" or b.rows[k]["lane"] != "normal"):
        return
    # One unconditional retained block at this source point. Require
    # the exact occurrence, including the runtime instruction offset.
    raw = only(r for r in b.raw["runtime"] if r["at"] == e["at"] and not r["cleanup"])
    # runtime_graph identifies the retained block but has no
    # independent instruction offsets. Limit this proof to a
    # retained terminator with the original statement count.
    if (not raw or dict(raw, k="RuntimeDrop") != run
            or run["runtime"] != [run["runtime"][0], e["at"][1]]):
        return
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"])
            or any(t not in graph for r in graph.values() for t in r["targets"])
            or only(i for i, r in graph.items() if not r["cleanup"] and r["at"] == e["at"]) != run["runtime"][0]
            or verify_retained(b, e, run, graph) != p):
        return
    block = graph[run["runtime"][0]]
    return (not block["flag"] and not block["dispatch"] and not block["box"]
            and len([i for i in block["targets"] if not graph[i]["cleanup"]]) == 1)


def replace(b, n, k):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    j = only(i for i in b.defs[l] if b.events[i]["k"] == "CallResult")
    w = same_place(b, n)
    if (j is None or w is None or set(b.defs[l]) != {j, w} or only(b.users[l]) != n
            or not (q := subscript(b, j)) or not q.mutable or not (via := typed(b, q))
            or not retained(b, n, k) or contrary(b, n)):
        return
    result, store, run = b.events[j], b.events[w], b.events[k]
    lhs = written(b, w)
    x = using(b, w)
    at = store["at"]
    changed = only(b.peers(at, "ReferentWrite", p))
    if (not lhs or lhs[-1] != "assign" or lhs[6:8] != q.op[:2] or changed is None or x is None
            or store["fields"] or store["op"] != "Use" or store["successor"] or not store["repr"]["glue"]
            or not noncopy(b.events[x]) or not b.events[x]["repr"]["glue"]
            or b.events[x]["place"]["local"] == l or b.events[x]["type"] != store["type"]
            or erased(store["type"]) != run["type"] or erased(result["type"]) != "&mut " + run["type"]
            or result["successor"] != [e["at"][0], 0] or b.pred[tuple(result["successor"])] != {tuple(result["at"])}
            or b.site(w)["macros"] or b.site(w)["span"] != b.site(w)["callsite"]
            or b.site(w)["span"] != list(q.op[:2]) or any(b.site(i) != b.site(w) for i in (n, changed, x))
            or not path_to(b, q.loan, j) or not path_to(b, j, n) or not path_to(b, n, w)):
        return
    end = only(i for i in b.peers(at, "LoanEnd") if edge_matches(b, q.loan, i))
    if (end is None or b.events[end]["imaginary"] or not continuous(b, q.loan, end)
            or b.events[end]["successor"] != [at[0], at[1]+1]):
        return
    return q, [q.loan, *via, w, changed, x, end]


def supplied(b, n, k, q, via, t, start):
    """A conditional assignment whose two hovers state the whole sequence.

    Re-derive the exact RHS and destination. The explicit conditions on
    the incoming value and the mutable borrow must be the same, in both
    styles on both targets. They must also describe the old-value drop.
    """
    from rv3_link_index_replacements import trace, captions

    path = agreement(t, start)
    width = len(t.words[0])
    if (not path or path == "On this path, " or not t.m.lane or width not in (4, 5)
            or not all(len(seq) == width and [h for h, _ in seq] == [path, path] + [""] * (width - 2)
                       for seq in t.words)
            or not (data := trace(b, q.result))):
        return
    index, root, ids, proof = data
    w, change, move, end = via[-4:]
    if (index != q or ids != [q.result, w, change] or len(proof) != 5
            or proof[:3] != [n, k, move] or proof[-1] != end
            or not (words := captions(b, q, root, ids, proof, t))):
        return
    refs, inputs, _ = words
    if (not inputs or inputs[0] != move or len(refs) != 2
            or refs[0] != (t.target, [0, width], [0, width])
            or refs[1][0] == t.target or refs[1][1:] != ([0, width], [0, width])
            or not all(check_path(b, u, b.by_target[j].m, path)
                       for j, *_ in refs for u in (n, k, w, change, move, end))):
        return
    # The original order of the first three links is part of the
    # controls. Include the supplier and the entire coincident call.
    order = (1, 2, 3, 0) if width == 4 else (1, 3, 4, 0, 2)
    return [(t.target, [i, 1], [i, 1]) for i in order] + refs[1:]


def receipts(b, n, k, q, via):
    w, end = via[-4], via[-1]
    root = b.events[q.loan]["place"]["local"]
    if not resolved_use(b, root, list(q.op[6:8]), True):
        return
    legs = outcomes(b, b.events[n]["at"][0])
    for t in b.participants[root]:
        m = t.m
        if (not (name := subject(b, q.loan, m)) or not binding(b, m.binding, root)
                or m.binding not in b.d.declared[m.handle] or q.op[6:8] not in b.d.tokens[m.handle]
                or not all(on_site(b, u, m) for u in (q.loan, q.result, n, k, w, end))):
            continue
        start = t.match(quote(f"Rust borrows {name} mutably for {q.text}."),
                        "[Mm]" + quote(f"utable borrow of {name} for {q.text}."), context=qualifier(b, q.loan))
        drop = t.match(quote(f"Rust drops the old element of {name} before storing the new one."),
                       "[Dd]" + quote(f"rop the old element of {name} before replacing it."), context=qualifier(b, w))
        finish = t.match("[Tt]" + quote(f"he mutable borrow of {name} ends here."),
                         "[Tt]" + quote(f"he mutable borrow of {name} ends."), context=qualifier(b, end))
        if legs and (group := supplied(b, n, k, q, via, t, start)):
            yield group
            continue
        if legs and agreement(t, start) == "When ? succeeds, ":
            from rv3_link_index_replacements import trace
            from rv3_link_index_results import slots, success

            data = trace(b, q.result)
            points = slots(b, q)
            if (not data or not points or t != points[0] or len(data[3]) != 5
                    or data[2] != [q.result, w, via[-3]] or data[3][:3] != [n, k, via[-2]]
                    or data[3][-1] != end or len(t.words[0]) not in (5, 6)):
                continue
            returned = len(t.words[0]) == 6
            check = success(b, q, *data[2:], points, name, receipt=returned)
            if check:
                refs, _ = check
                width = 1 + int(returned)
                # The same condition qualifies the result and drop.
                pair = (t.target, [3, width], [4, width])
                yield [start, pair, finish, (t.target, [0, 2], [0, 3]), refs[1]]
            continue
        path = agreement(t, drop)
        if (path in (None, "On this path, ") or path != agreement(t, start)
                or agreement(t, finish) not in ("", path) or bool(legs) != bool(path)
                or legs and not m.lane and not (len(legs) == 1 and legs[0][1] == "Continue" and "?" in path)
                or not all(check_path(b, u, m, path) for u in (n, k))):
            continue
        if all(a[0] < d[0] and d[0]+1 == z[0] for a, d, z in zip(start[1:], drop[1:], finish[1:])):
            yield [start, drop, finish]


def run(b):
    for n in b.kind["DropSite"]:
        e = b.events[n]
        if (not e["replace"] or e["place"]["projection"] != ["deref"]
                or not b.scratch(e["place"]["local"]) or b.rows[n]["rule"] or b.reasons[n]):
            continue
        k = only(b.peers(e["at"], "RuntimeDrop"))
        if k is None or b.rows[k]["rule"] or b.reasons[k] or not (proof := replace(b, n, k)):
            continue
        q, via = proof
        hits = only(receipts(b, n, k, q, via))
        if hits:
            b.record([n, k], hits, "old indexed element dropped before the store", via=via)
