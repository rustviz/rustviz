"""Whole value assignments after a break or a successful let test.

Require the actual value stored into the private slot, the single
delivery on the normal edge and both ends of the student's transfer.
"""
from rv3_arguments import sole
from rv3_borrows import issued, mut_required
from rv3_contact import access_name, anchors, column, field_at, lane
from rv3_destruction import verify_retained
from rv3_link_branch_products import condition, live
from rv3_link_conditional_moves import moves
from rv3_link_index_receivers import same_loan
from rv3_link_let_moves import chain, located
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, clause
from rv3_link_referents import binding, place
from rv3_link_updates import dot
from rv3_observe import LEND, READS, only, quote
from rv3_transfers import noncopy, using
from rv3_writes import written


def route(b, put):
    w = b.events[put]
    p = w["place"]
    l = p["local"]
    if (w.get("op") != "Use" or w["type"] != "std::string::String" or not b.root(l)
            or w["unsize_slice"] or w["successor"] is not None or b.v[l]["guard_ref"]):
        return
    j = using(b, put)
    if j is None or not noncopy(b.events[j]) or b.site(j) != b.site(put):
        return
    v = b.events[j]
    k = v["place"]["local"]
    a = b.definition(j)
    op = written(b, put)
    if (not op or op[-1] != "assign" or not op[0] == op[6] < op[7] < op[10] < op[11] == op[1]
            or b.site(put)["macros"] or not b.site(put)["span"] == b.site(put)["callsite"] == list(op[6:8])
            or only(i for i in b.defs[l] if b.events[i]["place"] == p and written(b, i) == op) != put
            or not b.scratch(k) or v["place"]["projection"] or v["fields"] or a is None
            or b.v[k]["copy_type"] or b.v[k]["source"]["macros"]
            or not b.v[k]["source"]["span"] == b.v[k]["source"]["callsite"] == list(op[10:12])
            or not w["repr"] == v["repr"] == b.events[a]["repr"] or not w["repr"]["glue"]
            or not w["type"] == v["type"] == b.v[k]["ty"] == b.events[a]["type"]
            or b.events[a]["place"] != v["place"] or b.events[a]["k"] != "Assignment"
            or list(b.peers(w["at"], READS | LEND)) != [j]
            or sole(b, a, READS | LEND) != j or not path_to(b, a, j)):
        return
    loss = only(moves(b, a))
    if not loss:
        return
    n, src, label, cue, lost = loss
    if (cue == "On this path, " or b.events[n]["place"]["local"] == l
            or not anchored(b, src.m) or tuple(b.site(n)["span"]) not in b.d.tokens[src.m.handle]
            or src.m.symbols[0].partition("@")[0] != label or b.events[n]["type"] != w["type"]):
        return
    return (n, a, j, put), op, src, label, cue, lost


def edge(b, a, put):
    """The replacement terminator must transfer control to this store."""
    w = b.events[put]
    d = only(k for k in b.kind["DropSite"] if b.events[k]["place"] == w["place"]
             and b.events[k]["normal"] == w["at"])
    if d is None:
        return
    e = b.events[d]
    if (not e["replace"] or not e["glue"] or b.site(d) != b.site(put)
            or b.pred[tuple(w["at"])] != {tuple(e["at"])} or not path_to(b, a, d)):
        return
    drops = list(b.peers(e["at"], "RuntimeDrop"))
    if not drops:
        if (e["tracked"] and not e["drop_live"] and not e["initialized"] and e["absent"] == [w["place"]]
                and not any(r["at"] == e["at"] for r in b.raw["runtime"])):
            return [d]
        return
    if len(drops) != 1 or e["absent"] or e["tracked"] and (not e["drop_live"] or w["place"] not in e["initialized"]):
        return
    run = b.events[drops[0]]
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if (not run["cleanup"] and run["glue"] and not run.get("guard") and not run.get("variant_gate")
            and verify_retained(b, e, run, graph) == e["place"]):
        return [d, *drops]


def token(b, l, h, m):
    use = binding(b, l, h[6:8], m)
    if not use or not anchored(b, m) or m.symbols[0].partition("@")[0] != m.column:
        return
    key = m.binding
    root = only(k for k, label in b.d.columns.items() if label == m.column.partition(".")[0]
                and b.binding(m, k) == key)
    if root is not None and use[:2] in b.d.tokens[root]:
        return use


def loop(b, path, h, src, label, cue, lost, old):
    n, a, _, put = path
    w = b.events[put]
    l = w["place"]["local"]
    loc = only(r for r in b.d.hir["cycle"] if r[4] == b.owner and r[:4] == h[10:14])
    if (not loc or h[3] != h[13] or w["place"]["projection"] or w["fields"] or b.v[l]["ty"] != w["type"]):
        return
    jump = only(r for r in b.d.hir["jump"] if r[4] == b.owner and r[6:] == (loc[5], "break"))
    x, z = b.site(n)["span"]
    if (not jump or jump[:4] + loc[:4] not in b.d.hir["exits"]
            or not loc[6] <= jump[0] < x < z == jump[1] < loc[7]
            or not h[2] < jump[2] == jump[3] == src.m.line < h[3]):
        return
    for t, dst in anchors(b, l):
        m = t.m
        if (m.line != h[3] or m.end != m.line or m.endpoints != (m.handle, None)
                or not lane(b, put, m) or not token(b, l, h, m) or not condition(b, n, m, cue)
                or access_name(b, put, m) != dst):
            continue
        ex = quote(f"{dst} receives the value moved from {label}.")
        br = quote(f"Store the value moved from {label} in {dst}.")
        if len(old) == 2 and mut_required(b, m, w["place"]):
            why = quote(f"the replacement String (requires mut on {dst}).")
            hit = clause(t, cue, ["[Rr]" + quote(f"ust drops the old value in {dst} before replacing it."), ex,
                                  quote(dst + " now owns ") + why],
                         ["[Oo]" + quote(f"ld value in {dst} dropped."), br, quote(dst + " owns ") + why])
        elif len(old) == 1:
            hit = clause(t, cue, [quote(f"{dst} now owns a String."), ex],
                         [quote(f"{dst} owns a String."), br])
        else:
            continue
        if hit:
            b.record(path, [lost, hit], "break value moved into a named binding", via=old,
                     rows={h[3]: "completion of this loop assignment"})
            break


def referent(b, put, d, cue):
    """The old value is dropped through the pointer.

    Verify the pointer up to the drop and its direct success edge.
    Require the write on the original lender as well as the pointer.
    """
    w = b.events[put]
    p = w["place"]
    l = p["local"]
    ref = only(b.peers(w["at"], "ReferentWrite", p))
    a = only(z for z in b.defs[l] if not b.events[z]["place"]["projection"])
    if (ref is None or b.events[ref]["successor"] is not None or b.site(ref) != b.site(put)
            or a is None or not b.reaches(a, d) or b.site(a)["macros"] or b.site(a)["span"] != b.site(a)["callsite"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == b.site(a)["span"])):
        return
    j = issued(b, a)
    if j is None or b.site(j) != b.site(a):
        return
    q = b.events[j]
    u = q["place"]["local"]
    if (q["kind"] != "Mut { kind: Default }" or q["store"] != dict(local=l, projection=[])
            or q["place"]["projection"] or q["fields"] or not b.root(u)
            or b.v[l]["ty"] != "&mut " + b.v[u]["ty"] or not same_loan(b, q) or not live(b, j, put)):
        return
    out = []
    for t in b.participants[u]:
        m = t.m
        target = column(b, u, m, field=True)
        if (not target or not dot(b, put, m) or not anchored(b, m)
                or m.symbols[0].partition("@")[0] != target or not binding(b, u, b.site(a)["span"], m)
                or not condition(b, put, m, cue) or target.split(".")[1:] != w["fields"]):
            continue
        if w["fields"]:
            if (len(w["fields"]) != 1 or field_at(b.d.members[m.binding],
                    (p["projection"][1]["field"],)) != w["fields"][0]):
                continue
        root = b.root(l)
        hit = clause(t, cue, "[Tt]" + quote(f"his writes a new value to {target} through {root}."),
                     quote(f"{target} is updated through {root}."))
        if hit:
            out.append((ref, hit, [a, j]))
    return only(out)


def assignment(b, path, h, src, label, cue, lost, old):
    n, _, _, put = path
    w = b.events[put]
    p = w["place"]
    l = p["local"]
    kind = b.v[l]["ty"]
    leg = chain(b, n, h, cue)
    if (not leg or len(old) != 2 or h[2] != h[3] or src.m.lane
            or list(h[10:12]) != b.site(n)["span"] or not condition(b, n, src.m, cue)):
        return
    for t in b.participants[l]:
        m = t.m
        use = token(b, l, h, m) if m.role == "dot" else None
        if not use or not located(b, put, m, leg) or not condition(b, put, m, cue):
            continue
        r = p["projection"]
        extra, others, via = [], [], []
        if not r:
            if kind != w["type"] or w["fields"] or use[:2] != h[6:8]:
                continue
            dst = access_name(b, put, m)
            if not dst or dst != m.column:
                continue
            hit = clause(t, cue, quote(f"{dst} receives the value moved from {label}."),
                         "[Ss]" + quote(f"tore the value moved from {label} in {dst}."))
        else:
            if r[:1] != ["deref"] or len(r) != 1 + len(w["fields"]):
                continue
            if b.v[l]["ref"] and not b.v[l]["immutable_ref"]:
                dst = place(b, put, h, m)
                if not dst or not (update := referent(b, put, old[0], cue)):
                    continue
                extra, others, via = [update[0]], [update[1]], update[2]
            elif (r == ["deref"] and kind == "std::boxed::Box<std::string::String>"
                  and use[1] == h[7] and b.d.source[h[6]:use[0]].strip() == b"*"):
                dst = access_name(b, put, m)
                if dst != "*" + m.column:
                    continue
            else:
                continue
            hit = clause(t, cue, "[Tt]" + quote(f"his assignment writes a new value to {dst}."),
                         quote(f"{dst} is written here."))
        if not hit:
            continue
        arrow = only(x for x in b.overlays[1, l] if x.m.role == "arrow" and not x.m.lane
                     and x.m.line == x.m.end == h[2] and x.m.endpoints == (src.m.handle, m.handle)
                     and x.m.symbols == (src.m.symbols[0], m.symbols[0])
                     and column(b, l, x.m, 1, field=True) == m.column
                     and column(b, b.events[n]["place"]["local"], x.m, 0) == label)
        if not arrow or not condition(b, put, arrow.m, cue):
            continue
        text = "[Mm]" + quote(f"ove from {label} to {dst}.")
        transfer = clause(arrow, cue, text, text)
        if transfer:
            b.record([*path, *extra], [lost, transfer, hit, *others], "assignment after a successful let test",
                     via=[*old, *via])
            break


def whole_writes(b):
    for put in b.kind["Assignment"]:
        data = route(b, put)
        if not data or not (old := edge(b, data[0][1], put)):
            continue
        if data[1][2] == data[1][3]:
            assignment(b, *data, old)
        else:
            loop(b, *data, old)
