"""A returned reference through two overloaded, shared subscripts.

The first Index returns &&Vec<T>. Its reborrow supplies the second
Index. Only the last Ref into _0 is the returned reborrow. In particular
the earlier reborrow ends through the parameter, not through the result.
"""
from html import unescape

from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import on_site
from rv3_inventory import loc, region_points
from rv3_link_index import receiver_pair, subscript
from rv3_link_indexed_returns import chain
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import combined, typed
from rv3_link_o_subscripts_received import exact_key, receiver
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_paths import outcomes


def shared(b, i, depth, last):
    r = b.events[i]
    p, w = r["place"], r["store"]
    x, y = p["local"], w["local"]
    field = only(f for f in b.raw["projected_refs"] if f["at"] == r["at"])
    if (not field or field["deref"] != [[d, "shared"] for d in range(depth)]
            or any(field[k] != r[k] for k in ("store", "place", "region"))
            or r["k"] != "Borrow" or r["kind"] != "Shared" or r["loan"] is not None
            or p["projection"] != ["deref"] * depth or w["projection"] or r["fields"]
            or any(row["at"] == r["at"] for row in b.raw["loans"]) or contrary(b, i)):
        return False
    src, dst = b.v[x], b.v[y]
    if (any(not v["ref"] or not v["immutable_ref"] or not v["copy_type"] or v["guard_ref"]
            for v in (src, dst)) or src["ty"] != "&" * (depth - 1) + dst["ty"]
            or not dst["ty"].startswith("&") or dst["ty"].startswith("&mut ")):
        return False
    a = only(b.defs[y])
    if a is None or issued(b, a) != i:
        return False
    e = b.events[a]
    if (e["op"] != "Ref" or not e["auto_ref"] or e["unsize_slice"] or e["constant"]
            or e["fields"] or e["input"] or e["successor"] is not None
            or erased(e["type"]) != dst["ty"] or b.site(a) != b.site(i)):
        return False
    pts = set(region_points(b.raw["inferred"].get(str(r["region"]), "")))
    return tuple(r["at"]) in pts and tuple(last) in pts


def index_step(b, q):
    if not q or q.mutable or not typed(b, q) or not exact_key(b, q):
        return False
    e = b.events[q.result]
    block = b.blocks[e["at"][0]]
    dest = tuple(e["successor"])
    return (set(call(b, q.result).args) == {1} and block["checked"] and block["real"]
            and not block["cleanup"] and block["checked_targets"] == block["targets"]
            and edges(b, e["at"]) == [dest] and b.pred.get(dest) == {tuple(e["at"])}
            and not outcomes(b, e["at"][0]) and b.events[q.loan]["at"][0] == e["at"][0])


def transition(b, a, q, l):
    """The first loan ends just after its result supplies the next receiver."""
    p = dict(local=l, projection=[])
    issue = b.events[a.loan]
    here = b.events[q.loan]["at"]
    end = only(n for n in b.kind["LoanEnd"] if edge_matches(b, a.loan, n)
               and b.rows[n]["lane"] == "normal" and b.events[n]["at"] == here)
    last = only(b.peers(issue["at"], "ReferenceLastUse", p))
    boundary = only(b.peers(issue["at"], "CallerBoundary", p))
    if (end is None or last is None or boundary is None or b.events[last]["also_defines"]
            or b.events[boundary]["imaginary"] or b.events[boundary]["successor"] != b.events[a.result]["at"]
            or b.events[end]["imaginary"] or b.events[end]["successor"] != [here[0], here[1] + 1]
            or edges(b, here) != [tuple(b.events[end]["successor"])]
            or b.events[a.result]["successor"] != here or b.site(end) != b.site(q.loan)):
        return
    if (shared(b, a.loan, 1, here) and tuple(b.events[end]["successor"]) not in
            region_points(b.raw["inferred"][str(issue["region"])])):
        return [end, last, boundary]


def hover(b, a, q, n, l, name):
    full = [f"Rust reborrows *{name} immutably for {a.text}.",
            f"This is the last direct use of the reference in {name}.",
            f"index reborrows *{a.text} immutably.",
            f"The immutable reborrow through {name} ends here.",
            f"By the end of this reborrow, the function has finished using parameter {name} directly.",
            f"Rust uses a temporary immutable reference to access {q.text}.",
            f"This function returns an immutable reference to {q.text} by reborrowing the result of indexing."]
    brief = [f"Immutable reborrow of *{name} for {a.text}.", f"Last direct use of {name}.",
             f"Immutable reborrow of *{a.text} for index.", f"The immutable reborrow through {name} ends.",
             f"No further direct use of {name} once this reborrow ends.",
             f"Temporary immutable reference for {q.text}.",
             f"Return an immutable reference to {q.text} (a reborrow)."]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.lane or not m.hit or m.column != name or m.line != m.end
                or b.d.chosen.get(m.handle) != m.binding or not binding(b, m.binding, l)
                or not b.d.on_branch(m) or a.op[6:8] not in b.d.tokens[m.handle]
                or not all(on_site(b, j, m) for j in (a.loan, a.result, q.loan, q.result, n))
                or not receiver_pair(b, a, m) or not read(t, "", full, brief)
                or not all(combined(b, (t.target, [j, 1], [j, 1])) for j in (0, 2))):
            continue
        glyph = only(u for u in b.lines[m.line] if u.m.role == "call" and u.m.handle == m.handle)
        # The dot owns the output. The call contributes the two inputs
        # to the same dispatched hover. Check the original split too.
        for mark, indices in ((m, (1, 3, 4, 5, 6)), (glyph.m, (0, 2))):
            node = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == mark.id)
            if node is None or any(unescape(node.get("data-tooltip-" + key, "")) !=
                                   " ".join(style[i] for i in indices)
                                   for key, style in (("text", full), ("brief", brief))):
                break
        else:
            yield t.target, [6, 1], [6, 1]


def run(b):
    if b.raw["kind"] != "Fn" or not b.v[0]["immutable_ref"] or len(b.defs[0]) != 1:
        return
    w = b.defs[0][0]
    n = issued(b, w)
    if n is None:
        return
    source = only(b.defs[b.events[n]["place"]["local"]])
    i = issued(b, source) if source is not None else None
    if i is None or not b.scratch(b.events[i]["store"]["local"]):
        return
    j = only(b.defs[b.events[i]["place"]["local"]])
    if j is None or not (q := subscript(b, j, nested=True)) or not index_step(b, q):
        return
    first = only(b.defs[b.events[q.loan]["place"]["local"]])
    if (first is None or sole(b, first) != q.loan or not (a := subscript(b, first))
            or not index_step(b, a) or a.op[:2] != q.op[6:8]
            or not (start := receiver(b, a, nested=False)) or start[0] != a.text
            or q.text != f"{a.text}[{exact_key(b, q)[0]}]" or chain(b, q) != [i, source, n, w]):
        return
    _, l, name, via = start
    block = b.blocks[b.events[n]["at"][0]]
    end = block["end"]
    body = only(h for h in b.d.hir["body"] if h[4] == b.owner)
    span = tuple(b.site(n)["span"])
    if (not b.v[l]["arg"] or not body or b.sites[loc(end)]["span"] != [body[1], body[1]]
            or not block["checked"] or b.source(n) != "&" + q.text or b.site(i) != b.site(n)
            or not only(h for h in b.d.hir["tail"] if h[:2] == span)
            or not shared(b, q.loan, 2, end) or not shared(b, i, 1, end) or not shared(b, n, 1, end)
            or not (extra := transition(b, a, q, l))):
        return
    hit = only(hover(b, a, q, n, l, name))
    if not hit:
        return
    track = [*via, *extra, *q.inputs(), j, i, source, n, w]
    if not b.reasons[q.loan] and not b.rows[q.loan]["rule"]:
        b.record([q.loan], [(hit[0], [2, 1], [2, 1])], "shared reborrow for the second index receiver",
                 via=[k for k in track if k != q.loan])
    if not b.reasons[n] and not b.rows[n]["rule"]:
        b.record([n], [hit], "reborrow of the second index result into the return place",
                 via=[k for k in track if k != n])
