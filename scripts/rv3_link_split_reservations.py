"""A reservation and activation split over the two ends of a written call.

Follow the sole normal edge out of the intervening argument. A shared
borrow of the same local must finish on that edge. No reassignment or
early exit is admissible. Both end points stay on the same binding.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued, mut_required
from rv3_calls import call
from rv3_contact import column, resolved_use
from rv3_inventory import loc
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_phases import phases, same_row
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path, written_row
from rv3_receiver_order import overlay


def shared_input(b, shared, inner):
    """A named alias must itself reach the method as a shared reborrow."""
    direct = reference(b, shared)
    if direct is not None:
        return [direct]
    q = b.events[shared]
    k, l = q["store"]["local"], q["place"]["local"]
    v = b.v[k]
    i = only(b.defs[k])
    if (not b.root(k) or not b.root(l) or k == l or i is None or not v["user"] or v["guard_ref"]
            or q["store"]["projection"] or q["place"]["projection"] or q["fields"] or issued(b, i) != shared
            or b.site(i) != b.site(shared) or b.events[i]["auto_ref"] or not v["immutable_ref"]
            or v["ty"] != "&"+b.v[l]["ty"] or erased(b.events[i]["type"]) != v["ty"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == tuple(b.site(i)["span"]))
            or b.source(i) != "&"+b.root(l) or not resolved_use(b, l, b.site(i)["span"], False)
            or not inner.block["method"] or set(inner.args) != {1}):
        return
    send = inner.args[1]
    stage = b.definition(send)
    if stage is None or sole(b, stage) != send:
        return
    n = issued(b, stage)
    if (n is not None and reference(b, n) == stage and b.reaches(i, n)
            and b.events[n]["place"] == dict(local=k, projection=["deref", "deref"])
            and b.events[n]["kind"] == "Shared" and b.events[n]["loan"] is None
            and b.source(n) == b.root(k) and resolved_use(b, k, b.site(n)["span"], True)
            and b.site(n)["span"] == list(inner.argument(0)[:2])):
        return [i, n, stage, send]


def middle(b, p):
    """Exactly one returning call inside the other argument."""
    e = b.events[p.reserve]
    l = e["place"]["local"]
    before, start = e["at"]
    after, stop = b.events[p.activate]["at"]
    block = b.blocks[before]
    end = block["end"]
    if (before == after or start >= end[1] or b.pred.get((after, 0)) != {tuple(end)}
            or any(not b.blocks[k]["real"] or b.blocks[k]["cleanup"] or b.blocks[k].get("invalid")
                   for k in (before, after))
            or [list(s) for s in block["targets"] if not b.blocks[s[0]]["cleanup"]] != [[after, 0]]):
        return
    n = only(b.peers(end, "CallResult"))
    if n is None or b.events[n]["successor"] != [after, 0] or not includes(b, p.reserve, n):
        return
    inner = call(b, n)
    arg = p.invoke.argument(1)
    if (not inner or not inner.written or inner.result != n or inner.site["macros"] or not arg
            or not list(inner.written[:2]) == inner.site["span"] == inner.site["callsite"]
            or not arg[0] <= inner.written[0] < inner.written[1] <= arg[1]
            or not written_row(b, p.reserve) < inner.written[2] == inner.written[3] < p.invoke.written[3]):
        return
    visits = []
    for k, first, last in ((before, start+1, end[1]+1), (after, 0, stop)):
        for point in range(first, last):
            for j in b.at.get(loc((k, point)), ()):
                q = b.events[j]
                if q["place"]["local"] == l and b.rows[j]["lane"] == "normal":
                    visits.append(j)
    if not visits:
        return [n]
    shared = only(j for j in visits if b.events[j]["k"] == "Borrow")
    close = only(j for j in visits if b.events[j]["k"] == "LoanEnd")
    if shared is None or close is None:
        return
    r, last = b.events[shared], b.events[close]
    input_ids = shared_input(b, shared, inner)
    a, z = b.site(shared)["span"]
    if (r["kind"] != "Shared" or r["loan"] in (None, e["loan"]) or r["region"] == e["region"]
            or not same_loan(b, r) or not input_ids or not includes(b, shared, n)
            or includes(b, shared, p.activate) or not edge_matches(b, shared, close)
            or r["at"][0] != before or r["at"][1] >= end[1] or last["at"] != end
            or last["successor"] != [after, 0] or b.site(close) != inner.site
            or not arg[0] <= a < z <= arg[1] or b.site(shared)["macros"]
            or b.site(shared)["span"] != b.site(shared)["callsite"]):
        return
    for j in visits:
        if j in (shared, close):
            continue
        q = b.events[j]
        if q["k"] not in ("ReferenceLastUse", "CallerBoundary") or q["at"] != r["at"]:
            return
    return [n, *visits, *input_ids]


def span(b, i):
    e = b.events[i]
    if e["loan"] is None or same_row(b, i) != [i] or not same_loan(b, e):
        return
    p = phases(b, i)
    if not p or p.end is None:
        return
    c = p.invoke
    q, w, r = (b.events[n] for n in (p.store, p.move, c.result))
    a, z, first, last = c.written[:4]
    start = written_row(b, i)
    slot = b.v[q["place"]["local"]]
    if (not first <= start < last or set(c.args) != {1, 2} or c.args[1] != p.move
            or r["arity"] != 2 or c.written[-2] != 2 or not c.argument(1)
            or not all(b.site(n)["span"] == b.site(n)["callsite"] == [a, z] and not b.site(n)["macros"]
                       for n in (p.activate, p.move, p.end, c.result))
            or b.site(i) != b.site(p.store) or written_row(b, p.store) != start
            or b.d.source[z-1:z] != b")" or c.block["callee"] != r["callee"]
            or b.d.source[c.written[6]:c.written[7]].decode().split("::")[-1] != c.function
            or not slot["ref"] or slot["immutable_ref"] or q["unsize_slice"] or q["fields"] or w["fields"]
            or slot["ty"] != erased(w["type"]) or w["ordinal"] != 1 or q["place"] != e["store"]
            or b.events[p.end]["at"] != r["at"] or b.events[p.end]["successor"] != r["successor"]):
        return
    if not p.method() and (r["callee"] != "std::mem::replace" or c.function != "replace"):
        return
    via = middle(b, p)
    if via:
        return p, via


def display(b, p, m):
    e = b.events[p.reserve]
    l = e["place"]["local"]
    key = m.binding
    if (not key or (key.body, key.local) != (b.body, l) or not anchored(b, m)
            or column(b, l, m, field=True) != m.column or b.v[l]["guard_ref"] or not b.v[l]["user"]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    a, z = b.site(p.reserve)["span"]
    root = m.column.partition(".")[0]
    h = only(h for h, label in b.d.columns.items() if label == root and b.binding(m, h) == key)
    use = only(q for q in b.d.hir["use"] if q[4] == b.owner and q[5:7] == (key.start, key.stop)
               and q[-1] == key.name and a <= q[0] < q[1] <= z)
    if not h or not use or use[:2] not in b.d.tokens[h] or not resolved_use(b, l, list(use[:2]), True):
        return
    path = e["place"]["projection"]
    src = b.source(p.reserve)
    if e["fields"]:
        if len(e["fields"]) != 1:
            return
        field = e["fields"][0]
        if (not only(q for q in b.d.hir["field"] if q[:2] == (a, z) and q[4] == b.owner
                     and q[6:8] == use[:2] and q[-1] == field)
                or src != key.name+"."+field or m.column != root+"."+field):
            return
        if path == ["deref", {"field": 0}] and b.v[l]["ty"].startswith("&mut "):
            return m.column, ""
        if (path == [{"field": 0}, "deref"] and b.d.members[key].get((0,)) == field
                and (use[1]+1, z) in b.d.tokens[m.handle] and not p.method()):
            return "*"+m.column, ""
        return
    if root != m.column or h != m.handle or not p.method():
        return
    ty = b.v[l]["ty"]
    if not path and src == key.name and mut_required(b, m, e["place"]):
        return root, f" (requires mut on {root})"
    if path == ["deref"] and src == key.name and ty.startswith("&mut "):
        return "*"+root, ""
    if path == ["deref", "deref"] and src == "(**"+key.name+")" and ty.startswith("&mut &mut "):
        return "**"+root, ""


def closing(b, p, t, name, actor):
    """Check the actual circle on the closing parenthesis, row and axis."""
    m = t.m
    node = only(v for v in b.d.panel.iter() if v.get("data-rv-id") == m.id)
    if (node is None or node.tag.rsplit("}", 1)[-1] != "circle" or node.get("transform")
            or node.get("data-hash") != m.handle or b.d.physical.get(int(node.get("data-rv-line", 0))) != m.line
            or float(node.get("cx", "nan")) != b.d.axes.get(m.handle)
            or float(node.get("cy", "nan"))+5 != b.d.baselines.get(m.line)):
        return
    if p.method():
        ex = f"{name} borrows {actor} mutably."
        br = f"Mutable borrow of {actor} for {name}."
    else:
        ex = f"This call borrows {actor} mutably."
        br = f"Mutable borrow of {actor} for the call."
    left = [ex, f"The mutable borrow of {actor} ends when {name} returns."]
    right = [br, f"The mutable borrow of {actor} ends on return from {name}."]
    if (any([v for _, v in seq[:2]] != words for seq, words in zip(t.words, (left, right)))
            or any(head for seq in t.words for head, _ in seq)
            or not all(check_path(b, n, m, "") for n in (p.activate, p.move, p.end))):
        return
    if not p.method() and not overlay(b, t):
        return
    return t.match(list(map(quote, left)), list(map(quote, right)))


def proof(b, p, t):
    m = t.m
    if (not dot(b, p.reserve, m) or m.lane or not overlay(b, t)
            or m.symbols[1] or m.symbols[0].partition("@")[0].partition(".")[0] != m.column.partition(".")[0]
            or not all(check_path(b, n, m, "") for n in (p.reserve, p.store))):
        return
    who = display(b, p, m)
    if not who:
        return
    actor, why = who
    left = f"The call needs a mutable reference to {actor}{why}."
    right = f"The call needs mutable access to {actor}{why}."
    if m.words != [left, right]:
        return
    got = t.match(quote(left), quote(right))
    last = p.invoke.written[3]
    end = only(u for u in b.lines[last] if u.m.role == "dot" and u.m.handle == m.handle
               and u.m.binding == m.binding and u.m.column == m.column and u.m.symbols == m.symbols
               and not u.m.lane and u.m.line == u.m.end == last and u.m.endpoints == m.endpoints)
    if got and end:
        done = closing(b, p, end, p.invoke.function, actor)
        if done:
            return [got, done]


def split_reservations(b):
    for i in b.kind["Reservation"]:
        result = span(b, i)
        if not result:
            continue
        p, via = result
        if any(b.rows[j]["rule"] or b.reasons[j] for j in p.cuts()):
            continue
        l = b.events[i]["place"]["local"]
        hits = only(h for t in b.participants[l] if (h := proof(b, p, t)))
        if hits:
            b.record(p.cuts(), hits, "activation on the closing row after a single returning input",
                     via=[*via, p.end, p.invoke.result], rows={p.invoke.written[3]: "closing row of this call"})
