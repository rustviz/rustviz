"""A consumed callable whose result is reborrowed twice into _0.

The first Ref and its kill are premises of this proof. Do not claim
them from the description of the second Ref. Require both storage
kills even to read the call result on this particular carrier.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_contact import column, on_site
from rv3_inventory import loc
from rv3_link_call_refs import reborrow
from rv3_link_consumed import linked
from rv3_link_o_projections import binding
from rv3_link_patterns import path_to
from rv3_link_return_evidence import checked, outputs, previous, segment, source, storage
from rv3_link_return_refs import exact, invoked
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row


def provider(b, i):
    """A no-argument call of this parameter, with its unit argument pack."""
    e = b.events[i]
    if (e["callable"] != "FnOnce" or e["callee"] != "std::ops::FnOnce::call_once"
            or e["op"] != "Call" or e["fields"] or e["arity"] != 2 or e["unsize_slice"]
            or not e["successor"] or e["successor"][1] or not checked(b, e["at"][0])
            or edges(b, e["at"]) != [tuple(e["successor"])]
            or b.pred.get(tuple(e["successor"])) != {tuple(e["at"])}
            or outcomes(b, e["at"][0]) or not source(b.site(i))):
        return
    frame = invoked(b, i)
    if not frame:
        return
    c, l, via = frame
    n, a, recv, pack, arg = via
    p, r = b.events[n], b.events[recv]
    w, move = b.events[pack], b.events[arg]
    v = b.v[l]
    start = only(k for k in b.kind["Parameter"] if b.events[k]["place"] == p["place"])
    if (not v["arg"] or v["ref"] or b.defs[l] or start is None or not b.reaches(start, n)
            or only(k for k in b.users[l] if b.events[k]["k"] == "Move") != n
            or b.events[a]["unsize_slice"] or w["unsize_slice"] or not w["unit"]
            or b.site(n) != b.site(a) or any(b.site(j) != c.site for j in (i, pack, recv, arg))
            or p["type"] != b.events[a]["type"] or r["type"] != p["type"]
            or r["repr"] != p["repr"] or r["place"] != b.events[a]["place"]
            or w["place"] != move["place"] or w["aggregate"] != dict(kind="tuple", arity=0, constants=[])
            or move["type"] != "()" or move["fields"] or w["fields"]
            or not path_to(b, a, pack) or not path_to(b, pack, recv)
            or tuple(c.site["span"]) != c.written[:2] or c.written[8] != written_row(b, i)
            or only(h for h in b.d.hir["application"] if h[4] == b.body and h[6:8] == c.written[6:8]) != c.written):
        return
    return c, l, [*via, start]


def forward(b, o):
    """Both slots are anonymous. Neither can be read for another purpose."""
    if (o.cut is None or not b.events[o.store]["auto_ref"] or b.v[0]["immutable_ref"]
            or b.events[o.issue]["kind"] != "Mut { kind: Default }"
            or erased(b.events[o.store]["type"]) != b.v[0]["ty"]):
        return
    first = previous(b, o.issue)
    if first is None:
        return
    q = b.events[first]
    l = q["place"]["local"]
    i = only(b.defs[l])
    if i is None or b.events[i]["k"] != "CallResult" or not b.scratch(l):
        return
    proof = provider(b, i)
    if not proof:
        return
    c, local, via = proof
    initial = reborrow(b, c)
    if not initial or initial[1] != first or b.site(o.issue) != c.site or b.site(first) != c.site:
        return
    store = initial[2]
    leg = segment(b, first, o.issue)
    if (not leg or len(leg) < 2 or leg[0][0] != o.path[0][0]
            or b.events[o.issue]["region"] == q["region"] or only(b.users[l]) != first
            or sole(b, store, {"Borrow"}) != o.issue or not b.reaches(store, o.issue)
            or any(not b.sites[loc(pt)].get("ends_slot") or not source(b.sites[loc(pt)]) for pt in leg[1:])):
        return
    cut = storage(b, first, leg + o.path)
    if (cut is not None and cut != o.cut and tuple(b.events[cut]["at"]) in leg[1:]
            and all(b.rows[j]["lane"] == "normal" for j in [*via, i, first, store, cut])):
        return c, local, [*via, i, first, store, cut, o.issue, o.store, o.cut]


def targets(b, c, l, n):
    name = b.root(l)
    tail = ["Rust reborrows it.", "This function returns a second reborrow.",
            "Tracking through both temporaries ends before return."]
    receipt = [[f"{name}’s value has moved.", f"You can’t use {name}.",
                f"This call to {name} produces a temporary mutable reference.", *tail],
               [name + " moved.", "Unusable.", f"{name} returns a temporary mutable reference.", *tail]]
    def placed(m):
        return (m.hit and not m.lane and not b.d.stroke_lanes.get(m.id) and m.line == m.end
                and on_site(b, c.result, m) and on_site(b, n, m))
    for t in b.participants[l]:
        m = t.m
        k = m.binding
        if (not placed(m) or not dot(b, n, m) or not binding(b, k, l)
                or column(b, l, m) != name or k not in b.d.declared[m.handle]
                or m.symbols[1] or m.symbols[0].partition("@")[0] != name
                or not {c.written[6:8], (k.start, k.stop)} <= b.d.tokens.get(m.handle, set())
                or not check_path(b, c.result, m, "") or t.words != [[("", x) for x in seq] for seq in receipt]):
            continue
        for a in b.overlays[0, l]:
            edge = a.m
            if (not placed(edge) or edge.role != "arrow" or edge.binding or edge.column
                    or edge.endpoints[0] != m.handle or edge.symbols != (m.symbols[0], name)
                    or b.binding(edge, m.handle) != k or exact(b, edge, l, c.written[6:8]) != name
                    or linked(b, n, c, l, edge, name, True) != name
                    or edge.words != [f"Move from {name} to the FnOnce call."] * 2):
                continue
            token = only(g for g in b.overlays[0, l] if placed(g.m) and g.m.role == "fn"
                         and not g.m.binding and not g.m.column and g.m.endpoints == edge.endpoints
                         and g.m.symbols == edge.symbols and g.m.words == [name, name])
            if token:
                yield [(t.target, [0, 6], [0, 6]), (a.target, [0, 1], [0, 1]), (token.target, [0, 1], [0, 1])]


def forwarded(b, kinds):
    if b.body != b.owner or b.raw["kind"] not in ("Fn", "AssocFn") or len(b.defs[0]) != 1:
        return
    o = only(outputs(b))
    route = forward(b, o) if o else None
    if not route:
        return
    c, l, chain = route
    hits = only(targets(b, c, l, chain[0]))
    if hits:
        for n in (c.result, o.issue, o.store, o.cut):
            kind = b.events[n]["k"]
            if kind in kinds and not b.rows[n]["rule"] and not b.reasons[n]:
                b.record([n], hits, "second reborrow of a callable result on return (" + kind + ")",
                         via=[j for j in chain if j != n])
