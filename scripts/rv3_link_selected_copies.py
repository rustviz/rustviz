"""Choose one of two shared reference values inside Some.

Both sides copy a named shared reference. The compiler can reborrow
one of the copies before the common Some instruction. Follow the two
bindings, including shadowed names, and require both path receipts.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_contact import anchors, resolved_use
from rv3_link_branch_products import condition, copied, live
from rv3_link_destructure import alternatives
from rv3_link_issuance import reference
from rv3_link_prepared_refs import anchored, clause, initializer
from rv3_link_updates import dot
from rv3_observe import LEND, READS, only, quote
from rv3_receipts import inputs
from rv3_transfers import using


def fork(b, arg, direct, adjusted):
    legs = sorted(h for h in b.d.hir["leg"] if h[4] == b.body and h[7:9] == arg[:2])
    if (len(legs) != 2 or len({h[5] for h in legs}) != 1 or [h[6] for h in legs] != [0, 1]
            or [h[-1] for h in legs] not in (["if", "else"], ["match", "match"])):
        return
    left, right = legs
    for leg, i in zip(legs, (direct, adjusted)):
        x, y = b.site(i)["span"]
        if not arg[0] < leg[0] < x < y < leg[1] <= arg[1]:
            return
    first, second = (b.events[i]["at"][0] for i in (direct, adjusted))
    pred = only(b.pred[second, 0])
    if not pred or first == second:
        return
    k = pred[0]
    block = b.blocks[k]
    test = only(b.peers(block["end"], READS))
    if (test is None or b.events[test]["op"] != "SwitchInt" or not b.events[test]["copy_type"]
            or b.events[test]["ordinal"] != 0 or not block["real"] or block["cleanup"]
            or not block.get("switch") or tuple(block["end"]) != pred or b.site(test)["macros"]):
        return
    if left[-1] == "if":
        if (block["switch"] != [["0", second]] or block.get("otherwise") != first
                or block["targets"] != [[second, 0], [first, 0]] or only(b.pred[first, 0]) != pred
                or b.events[test]["type"] != "bool" or tuple(b.site(test)["span"]) != left[11:13]
                or left[11:13] != right[11:13]):
            return
    else:
        hop = only(b.pred[first, 0])
        pattern = b.d.source[left[11]:left[12]].decode()
        if (not hop or hop[1] != 0 or not pattern.isdecimal() or b.d.source[right[11]:right[12]] != b"_"
                or block["switch"] != [[pattern, hop[0]]] or block.get("otherwise") != second
                or block["targets"] != [list(hop), [second, 0]] or only(b.pred[hop]) != pred
                or b.blocks[hop[0]]["targets"] != [[first, 0]] or not b.blocks[hop[0]]["real"]
                or b.site(test)["span"][0] != arg[0] or not b.source(test).startswith("match ")):
            return
    return test


def selected_use(b, p, site):
    """The exact HIR use and MIR debug local must have the same definition."""
    v = b.v[p]
    var = only(x for x in v.get("names", ()) if not x["place"]["projection"])
    use = only(h for h in b.d.hir["use"] if h[4] == b.body and list(h[:2]) == site["span"])
    if not var or not use or var["source"]["macros"] or var["name"] != use[-1]:
        return False
    span = use[5:7]
    key = b.d.by_definition.get((b.body, *span))
    return (key and key.local == p and key.name == use[-1]
            and list(span) == var["source"]["span"] == var["source"]["callsite"]
            and only(h for h in b.d.hir["definition"] if h[:2] == span and h[4] == b.body and h[-1] == use[-1]))


def selection(b, a):
    w = b.events[a]
    l = w["place"]["local"]
    if (b.body != b.owner or not b.root(l) or w["op"] != "Aggregate" or w["fields"] or w["place"]["projection"]
            or w["successor"] is not None or w["unsize_slice"] or only(b.defs[l]) != a or not b.v[l]["copy_type"]
            or w["aggregate"] != dict(adt="Option", arity=1, constants=[], destructor=False, fields=["0"],
                                      kind="enum", name="Some", variant=1)):
        return
    s = b.site(a)
    app = only(b.applications.get(tuple(s["span"]), ()))
    fields = inputs(b, a)
    if (not app or not fields or set(fields) != {0} or app[-2:] != (1, "call") or s["macros"]
            or s["span"] != s["callsite"] or app[0] != app[6] or b.d.source[app[6]:app[7]] != b"Some"):
        return
    arg = only(h for h in b.d.hir["argument"] if h[4:6] == app[4:6])
    j = fields[0]
    e = b.events[j]
    m = e["place"]["local"]
    v = b.v[m]
    t = v["source"]
    if (not arg or arg[6] != 0 or not app[7] < arg[0] < arg[1] < app[1] or t["macros"]
            or not list(arg[:2]) == t["span"] == t["callsite"] or not b.scratch(m)
            or e["k"] != "Move" or not e["move_out"] or not e["copy_type"] or e["fields"]
            or e["place"]["projection"] or e["ordinal"] != 0 or b.site(j) != s or e["op"] != "Aggregate"
            or not v["immutable_ref"] or not v["copy_type"] or v["ty"] != erased(e["type"])
            or not erased(w["type"]) == b.v[l]["ty"] == "std::option::Option<" + v["ty"] + ">"
            or only(p for p in b.users[m] if b.events[p]["k"] in READS | LEND) != j):
        return
    starts = b.defs[m]
    if len(starts) != 2 or not alternatives(b, m, j, starts):
        return
    for i in starts:
        q = b.events[i]
        if (q["k"] != "Assignment" or q["place"] != e["place"] or q["fields"] or q["type"] != e["type"]
                or q["successor"] is not None or q["unsize_slice"]):
            return
    h = only(i for i in starts if b.events[i]["op"] == "Use")
    k = only(i for i in starts if b.events[i]["op"] == "Ref")
    if h is None or k is None or (test := fork(b, arg, h, k)) is None:
        return
    r = issued(b, k)
    if r is None or reference(b, r) != k:
        return
    q = b.events[r]
    temp = q["place"]["local"]
    x = only(b.defs[temp])
    if (x is None or q["kind"] != "Shared" or q["k"] != "Borrow" or q["fields"]
            or q["place"]["projection"] != ["deref"] or not b.scratch(temp)
            or not b.v[temp]["immutable_ref"] or b.v[temp]["ty"] != v["ty"]
            or not b.site(x) == b.site(r) == b.site(k) or sole(b, x, LEND) != r
            or not b.reaches(x, r) or not live(b, r, j)):
        return
    parts = []
    for store in (h, x):
        n = using(b, store)
        if n is None:
            return
        u = b.events[n]
        p = u["place"]["local"]
        start = only(b.defs[p])
        site = b.site(n)
        if (start is None or not b.reaches(start, n) or not b.root(p) or b.v[p]["guard_ref"]
                or u["k"] != "Copy" or u["move_out"] or u["fields"] or u["ordinal"] != 0
                or u["place"]["projection"] or not u["copy_type"] or not b.v[p]["immutable_ref"]
                or b.events[start]["place"] != u["place"] or b.events[start]["type"] != u["type"]
                or not v["ty"] == erased(u["type"]) == erased(b.events[store]["type"]) == b.v[p]["ty"]
                or site != b.site(store) or site["span"] != site["callsite"] or site["macros"]
                or b.source(n) != b.root(p) or not selected_use(b, p, site)):
            return
        parts.append((n, store, start))
    if b.events[parts[0][0]]["place"] == b.events[parts[1][0]]["place"]:
        return
    return l, app, test, j, r, k, parts


def evidence(b, a, l, app, test, j, r, k, parts):
    for t, name in anchors(b, l):
        m = t.m
        h = initializer(b, a, m.binding)
        if (not h or h[:4] != app[:4] or not h[9] == app[3] or not shown(b, a, m, name)):
            continue
        goal = f"the Some payload of {name}"
        hits = []
        for side, (n, store, start) in enumerate(parts):
            other = parts[1-side][0]
            branch = only(piece(b, t, goal, n, other, side, app))
            if not branch:
                break
            hits.extend(branch)
        else:
            if len({(pos, *one) for pos, one, two in hits}) == len(hits):
                yield hits


def shown(b, n, m, name):
    # A shared column must resolve independently on this exact row.
    key = m.binding
    if not key or b.binding(m, m.handle) != key or b.events[n]["place"]["local"] != key.local:
        return False
    if m.handle in b.d.chosen:
        if b.d.chosen[m.handle] != key or (b.events[n]["k"] == "Copy"
                and not resolved_use(b, key.local, b.site(n)["span"], True)):
            return False
    elif (b.events[n]["k"] != "Copy" or b.d.shared.get((m.handle, m.line)) != key
          or key not in b.d.declared[m.handle] or len(b.d.declared[m.handle]) != 2):
        return False
    return (dot(b, n, m) and anchored(b, m) and m.column == name and m.symbols[0].partition("@")[0] == name
            and not m.symbols[1] and m.binding.name == name
            and b.d.stroke_lanes.get(m.id, "") == m.lane)


def piece(b, dest, goal, n, other, adjusted, app):
    p = b.events[n]["place"]["local"]
    for t, name in anchors(b, p):
        if not shown(b, n, t.m, name) or copied(b, n, t.m) != name or name != b.root(p):
            continue
        for cue in dict.fromkeys(head for head, _ in dest.words[0]):
            if (not cue or cue == "On this path, " or any(not condition(b, n, m, cue) or condition(b, other, m, cue)
                                                        for m in (t.m, dest.m))):
                continue
            read = clause(t, cue, "[Tt]" + quote(f"his copies the immutable reference in {name}."),
                          "[Cc]" + quote(f"opy from {name}."))
            if adjusted:
                prep = clause(t, cue, "[Tt]" + quote(f"his prepares a copy of {name} to reborrow for {goal}."),
                              "[Rr]" + quote(f"eborrow through a copy of {name} for {goal}."))
                loan = clause(t, cue, "[Tt]" + quote(f"he immutable borrow of the value behind {name} starts here."),
                              "[Tt]" + quote(f"he value behind {name} borrowed (immutable)."))
                noun = f"an immutable reference to what the copy of {name} points to"
                steps = [read, prep, loan]
            else:
                noun = f"a copy of {name}"
                prep = clause(t, cue, "[Tt]" + quote(f"his prepares {noun} for {goal} if the assignment is reached."),
                              quote(f"{noun} prepared for a possible assignment to {goal}."))
                steps = [read, prep]
            if not all(steps) or any(x[s][0] >= y[s][0] for x, y in zip(steps, steps[1:]) for s in (1, 2)):
                continue
            line = app[3]
            if app[2] == line:
                ex = f"{goal} receives {noun}."
                br = f"store {noun} in {goal}."
            else:
                end = f" at binding (L{line})." if adjusted else f" once the let ends on L{line}."
                ex = f"{goal} receives {noun}{end}"
                br = f"{goal} gets {noun} at binding (L{line})."
            hit = clause(dest, cue, quote(ex), quote(br))
            if hit:
                yield [*steps, hit]


def selected_copies(b):
    for a in b.kind["Assignment"]:
        data = selection(b, a)
        if not data or not (hits := only(evidence(b, a, *data))):
            continue
        l, app, test, j, r, k, parts = data
        reads = [parts[0][0], parts[1][0]]
        stores = [parts[0][1], parts[1][1], k, j]
        via = [test, r, a, parts[0][2], parts[1][2]]
        for group, other in ((stores, reads), (reads, stores)):
            if not any(b.rows[i]["rule"] or b.reasons[i] for i in group):
                b.record(group, hits, "two reference copies selected inside Some", via=[*via, *other])
