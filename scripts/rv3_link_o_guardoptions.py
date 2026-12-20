"""A loan created before a guarded match and used only by its Some guard.

At the discriminant the None edge loses the loan. The other edge passes
through a FalseEdge and reaches a call, or one of two calls selected by
a Boolean in the guard. Require the specific later ends on the opposite
lane and the exact reborrow or closure capture supplying each call.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_captures import closure_at
from rv3_contact import resolved_use
from rv3_end_origins import switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, names
from rv3_link_call_ends import continuous
from rv3_link_captured import construction, environment
from rv3_link_issuance import reference
from rv3_link_o_captureloans import argument, invoke
from rv3_link_o_captureremnants import creator
from rv3_link_o_projections import binding
from rv3_link_o_testlanes import holder
from rv3_link_phases import reservation
from rv3_link_possible import origin
from rv3_observe import Body, LEND, only
from rv3_paths import outcomes
from rv3_transfers import using


def gate(b, n):
    e = b.events[n]
    k, dest = e["at"][0], e["successor"][0]
    bb = b.blocks[k]
    other = only(t for t in bb["targets"] if t != e["successor"])
    if (not other or other[1] or e["successor"][1] or bb["end"] != e["at"] or outcomes(b, k)
            or not bb["checked"] or not bb["real"] or bb["cleanup"] or bb.get("invalid")
            or len(bb["targets"]) != 2 or bb["targets"] != bb["checked_targets"]
            or not b.blocks[dest]["real"] or b.blocks[dest]["cleanup"]):
        return
    fail = decision(b, k, dest)
    ok = decision(b, k, other[0])
    if (not fail or not ok or fail[0][:2] != ("variant", "None") or ok[0][:2] != ("variant", "Some")
            or fail[1] != ok[1] or b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"]):
        return
    case, via = ok
    j = case[4]
    test = b.events[j]
    read = b.events[via[0]]
    if (read["k"] != "Move" or not read["move_out"] or read["type"] != "isize"
            or test["place"] != read["place"] or not test.get("variants")
            or test["at"] != [k, bb["end"][1] - 1] or test["successor"] is not None
            or bb.get("switch") != [["1", other[0]]] or bb.get("otherwise") != dest):
        return
    p = test["input"]
    l = p["local"]
    if (not b.v[l]["arg"] or p["projection"] or b.defs[l] or not b.root(l)
            or not b.v[l]["ty"].startswith("std::option::Option<")
            or [(v["index"], v["name"], v["tag"], v["arity"]) for v in test["variants"]]
            != [(0, "None", "0", 0), (1, "Some", "1", 1)]
            or not resolved_use(b, l, b.site(j)["span"], True)
            or b.source(n) != "match " + b.root(l) or b.site(j)["span"][1] != b.site(n)["span"][1]):
        return
    entry = b.blocks[other[0]]
    body = only(entry["targets"])
    if (not body or body[1] or not entry["real"] or entry["cleanup"] or not entry["checked"]
            or entry["end"] != other or entry["checked_targets"] != [body, e["successor"]]
            or b.pred.get(tuple(other)) != {tuple(e["at"])}
            or b.pred.get(tuple(body)) != {tuple(other)}):
        return
    return case, via, body[0]


def forwarded(b, i, a, key):
    """Recover a named reference, or the only member of a named closure."""
    q = b.events[i]
    slot = q["store"]["local"]
    v = b.v[slot]
    suffix = holder(b, i, a)
    ref = "&" if q["kind"] == "Shared" else "&mut "
    if (suffix is None or only(b.defs[slot]) != a or b.events[a]["auto_ref"]
            or v["ty"] != ref + b.v[key.local]["ty"] or erased(b.events[a]["type"]) != v["ty"]):
        return
    if suffix:
        if (ref != "&mut " or b.source(i) != ref + key.name or not v.get("pattern")
                or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == b.site(i)["span"])
                or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                            and list(h[:2]) == b.site(i)["span"] and list(h[10:12]) == v["pattern"]["span"])):
            return
        return a, suffix, []
    m = sole(b, a, {"Move"})
    if m is None:
        return
    w = only(b.peers(b.events[m]["at"], "Assignment"))
    child = closure_at(b.events[w]) if w is not None else None
    if child not in b.d.bodies or child == b.body or b.site(i) != b.site(w):
        return
    captured = b.v[b.events[w]["place"]["local"]]
    if (not captured["user"] or not captured.get("pattern")
            or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                        and list(h[:2]) == b.site(w)["span"] and list(h[10:12]) == captured["pattern"]["span"])):
        return
    inner = Body(b.d, b.d.bodies[child], b.target)
    built = construction(inner)
    f = only(environment(inner))
    if (not built or not creator(inner, built) or built[1:] != (w, {0: m})
            or not f or not f.by_ref or f.through or f.binding != key or f.operand != m
            or f.ty != b.v[key.local]["ty"] or f.immutable != (ref == "&")
            or b.events[m]["type"] != b.events[a]["type"] or b.definition(m) != a):
        return
    return w, "", [m, w]


def user(b, w, c, named):
    at = b.events[c.result]["at"]
    slot = b.events[w]["place"]
    l = slot["local"]
    j = only(k for k in b.users[l] if b.events[k]["k"] in LEND and b.events[k]["at"][0] == at[0])
    if j is None or not b.reaches(w, j) or not resolved_use(b, l, b.site(j)["span"], False):
        return
    q = b.events[j]
    if named:
        if q["k"] != "Reservation" or q["place"] != dict(slot, projection=["deref"]):
            return
        phase = reservation(b, j)
        if phase and phase.invoke.result == c.result and c.args == {1: phase.move} and c.target() == c.function:
            return list(phase.cuts())
        return
    a = reference(b, j)
    if a is None or q["place"] != slot or q["k"] != "Borrow":
        return
    if c.target() == b.root(l):
        found = invoke(b, j, a)
        if not found or set(c.args) != {1, 2}:
            return
        p = c.args[2]
        stage = b.definition(p)
        if stage is None or not b.events[p]["move_out"] or b.events[p]["type"] != b.events[stage]["type"]:
            return
        agg = b.events[stage].get("aggregate")
        if not agg or agg["kind"] != "tuple" or agg["arity"] != c.written[-2] or agg["constants"]:
            return
        more = [stage, p]
    else:
        found = argument(b, j, a)
        if not found or set(c.args) != {1} or c.target() != c.function or b.source(j) != "&" + b.root(l):
            return
        more = []
    if found[0].result == c.result:
        return [j, a, *found[1], *more]


def selected(b, case, entry, ends):
    """Partition the guard call blocks, without relying on their order."""
    if len(ends) == 1:
        n, = ends
        if b.events[n]["at"][0] == entry and outcomes(b, entry) == [case]:
            return [(n, "When Rust matches Some, ")], []
        return
    if len(ends) != 2:
        return
    bb = b.blocks[entry]
    if (not bb["checked"] or not bb["real"] or bb["cleanup"] or len(bb["targets"]) != 2
            or bb["targets"] != bb["checked_targets"] or outcomes(b, entry) != [case]):
        return
    pairs = {}
    inputs = []
    for n in ends:
        k = b.events[n]["at"][0]
        result = decision(b, entry, k)
        if (not result or result[0][0] != "bool" or outcomes(b, k) != [case, result[0]]
                or b.pred.get((k, 0)) != {tuple(bb["end"])} or inputs and inputs != result[1]):
            return
        inputs = result[1]
        pairs[result[0][1]] = n
    if set(pairs) != {True, False}:
        return
    read, source = (b.events[j] for j in inputs)
    if (read["k"] != "Move" or not read["move_out"] or source["op"] != "Use"
            or read["place"] != source["place"] or bb.get("invalid")
            or bb.get("switch") != [["0", b.events[pairs[False]]["at"][0]]]
            or bb.get("otherwise") != b.events[pairs[True]]["at"][0]):
        return
    u = using(b, inputs[-1])
    if u is None:
        return
    e = b.events[u]
    l = e["place"]["local"]
    if (e["k"] != "Copy" or not e["copy_type"] or e["type"] != "bool" or e["place"]["projection"]
            or not b.v[l]["arg"] or not b.root(l) or b.site(u) != b.sites[loc(bb["end"])]
            or not resolved_use(b, l, b.site(u)["span"], True)):
        return
    return [(pairs[flag], f"When matching Some and {b.root(l)} is {str(flag).lower()}, ")
            for flag in (False, True)], [*inputs, u]


def calls(b, i, w, suffix, entry, case, ends):
    path = selected(b, case, entry, ends)
    if not path:
        return
    branches, via = path
    for n, cue in branches:
        e = b.events[n]
        c = call(b, n)
        if (not continuous(b, i, n) or not c or not c.written or c.written[-1] != "call"
                or c.block.get("call_source") != "Normal" or not c.block["real"] or c.block["cleanup"]
                or bool(c.block.get("method")) != bool(b.events[c.result].get("callable"))
                or not c.block["checked"] or c.block["targets"] != c.block["checked_targets"]
                or edges(b, e["at"]) != [tuple(e["successor"])] or c.site["macros"]
                or c.site["span"] != c.site["callsite"] or b.events[c.result]["type"] != "bool"
                or b.events[c.result]["successor"] != e["successor"] or suffix not in names(b, i, n)):
            return
        value = user(b, w, c, bool(suffix))
        if not value:
            return
        via.extend([c.result, *value])
    return branches, via


def readings(b, key, n, case, branches, suffix, form):
    head = "The " + form + " borrow of " + key.name
    fail = [("", head + " ends for None and continues for Some.")]
    stem = "the " + form + " borrow of " + key.name + suffix + " ends"
    ex, br = [], []
    for idx, cue in branches:
        name = call(b, idx).target()
        ex.append((cue, f"{stem} when {name} returns."))
        br.append((cue, f"{stem} on return from {name}."))
    d = b.d
    for g in d.hir["guard"]:
        if g[4] != b.owner or g[6] != 0 or g[2] != g[3]:
            continue
        lane = str(g[5]) + "."
        a, z = (d.legs.get((b.owner, lane + side)) for side in ("0", "1"))
        if (not a or not z or a[-1] != "match" or z[-1] != "match" or a[4:8] != z[4:8]
                or a[4:8] not in d.hir["match"] or a[:4] not in d.hir["arm"] or z[:4] not in d.hir["arm"]
                or (b.owner, lane + "2") in d.legs or g[7:11] != a[8:12] or d.source[z[8]:z[9]] != b"_"
                or a[4] != b.site(n)["span"][0] or a[8:10] != tuple(b.sites[loc([case[3], 0])]["span"])
                or not d.source[a[8]:a[9]].startswith(b"Some(")
                or any(not g[0] <= b.site(idx)["span"][0] < b.site(idx)["span"][1] <= g[1]
                       for idx, cue in branches)):
            continue

        def dot(side, words):
            return only(t for t in b.participants[key.local] if t.m.binding == key and t.m.role == "dot"
                        and t.m.hit and t.m.line == t.m.end == g[2] and t.m.column == key.name
                        and t.m.lane == lane + side and d.on_branch(t.m)
                        and d.stroke_lanes.get(t.m.id, t.m.lane) == t.m.lane
                        and t.m.endpoints == (t.m.handle, None) and d.chosen.get(t.m.handle) == key
                        and (key.start, key.stop) in d.tokens[t.m.handle] and t.words == words)

        left = dot("0", [ex, br])
        right = dot("1", [fail, fail])
        if left and right and left.m.handle == right.m.handle and left.target != right.target:
            yield right.target, left.target


def checked(b, n):
    e = b.events[n]
    k = e["at"][0]
    l = e["place"]["local"]
    if (not b.root(l) or not b.v[l]["user"] or e["place"]["projection"] or not switch(b, n)
            or not (test := gate(b, n))):
        return
    i = only(j for j in b.kind["Borrow"] if edge_matches(b, j, n))
    if i is None or "" not in names(b, i, n) or not (base := origin(b, i, n)) or not continuous(b, i, n):
        return
    q = b.events[i]
    if q["at"][0] != k or q["kind"] not in ("Shared", "Mut { kind: Default }"):
        return
    key = only({t.m.binding for t in b.participants[l] if t.m.binding and binding(b, t.m.binding, l)})
    if not key or not (via := forwarded(b, i, base[1], key)):
        return
    w, suffix, moves = via
    case, steps, entry = test
    later = [u for u in b.kind["LoanEnd"] if u != n and edge_matches(b, i, u)]
    if not later or any(b.rows[u]["rule"] for u in later):
        return
    guard = calls(b, i, w, suffix, entry, case, later)
    if not guard:
        return
    seq, rest = guard
    form = "immutable" if q["kind"] == "Shared" else "mutable"
    if (hits := only(readings(b, key, n, case, seq, suffix, form))):
        return [n, *(u for u, _ in seq)], hits, [*base, *moves, *steps, *rest]


def run(b):
    for n in b.kind["LoanEnd"]:
        if (b.rows[n]["rule"] or b.reasons[n] or b.events[n]["loan"] is None
                or not (result := checked(b, n))):
            continue
        ids, (right, left), path = result
        width = len(ids) - 1
        # A single call-return is read by the existing end rules. It is
        # evidence for the split but does not need a second conclusion.
        if width == 1:
            claim = [n]
            path.extend(ids[1:])
        elif any(b.reasons[j] for j in ids[1:]):
            continue
        else:
            claim = ids
        refs = [(right, [0, 1], [0, 1]), (left, [0, width], [0, width])]
        b.record(claim, refs, "None releases the loan, Some carries it into the guard",
                 via=[j for j in dict.fromkeys(path) if j not in claim])
