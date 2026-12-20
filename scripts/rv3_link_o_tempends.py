"""Whole temporary destructors on the axis of an explicit call receipt.

This is a local identification, never a global binding. Require the
source-token glyph, incoming arrow and outgoing dot. On an assertion
row, follow the shared left reference through the comparison pair.
The other result of the same type has a separate drop on this row.
"""
from rv3_assertions import side
from rv3_borrows import erased, issued, issue_store, macro_call
from rv3_boundaries import edges
from rv3_calls import call, logo
from rv3_destruction import single_runtime
from rv3_inventory import region_points
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_patterns import path_to
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs


def checked(b, block):
    data = b.blocks[block]
    return (data["real"] and not data["cleanup"] and data["checked"]
            and data["targets"] == data["checked_targets"])


def match_legs(b, expr):
    """Use the unique HIR arm for each lane of this match."""
    legs = []
    for row in b.d.hir["leg"]:
        if row[4] != b.owner or row[-1] != "match" or row[7:11] != expr:
            continue
        key = f"{row[5]}.{row[6]}"
        leg = b.d.legs.get((b.owner, key))
        if leg != row[:4] + row[7:] or any(k == key for k, _ in legs):
            return []
        legs.append((key, leg))
    return legs


def whole(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    at = e["at"]
    v = b.v[l]
    if (not checked(b, at[0]) or p["projection"] or not b.scratch(l) or v["arg"] or v["user"] or v["ref"]
            or v["copy_type"] or not v["needs_drop"] or not e["drop_live"] or not e["normal"]
            or e["absent"] or e["initialized"] != [p] or e["glue_paths"] != [p] or e["drop_origins"]
            or b.blocks[at[0]]["end"] != at or edges(b, at) != [tuple(e["normal"])]
            or not e["arrivals"] or any(not u["whole"] or u["absent"] or not u["root"]
                                         or not u["any"] or u["parts"] or not u["via"] or u["via"][-1] != at[0]
                                         for u in e["arrivals"])):
        return
    n = single_runtime(b, i)
    w = only(b.defs[l])
    if (n is None or w is None or b.rows[n]["rule"] or b.reasons[n] or b.site(i) != b.site(n)
            or b.definition(i) != w or not b.reaches(w, i)
            or any(b.rows[k]["lane"] != "normal" for k in (i, n, w))):
        return
    r = b.events[n]
    graph = {u["bb"]: u for u in b.raw["runtime_graph"]}
    node = only(g for g in graph.values() if g["at"] == at and not g["cleanup"])
    if (not node or len(graph) != len(b.raw["runtime_graph"]) or node["flag"] or node["dispatch"]
            or node["box"] or node["op"] != "drop" or node["bb"] != r["runtime"][0]
            or any(x not in graph for x in node["targets"])
            or only(x for x in node["targets"] if not graph[x]["cleanup"]) is None
            or r["fields"] or r["pointer"] or r["saved"] or r["type"] != v["ty"]
            or b.events[w]["place"] != p or b.events[w]["fields"]
            or erased(b.events[w]["type"]) != v["ty"] or not b.events[w]["repr"]["glue"]
            or b.site(w) != v["source"]):
        return
    return w, n


def maker(b, w):
    e = b.events[w]
    if (e["k"] != "CallResult" or not checked(b, e["at"][0]) or not e["successor"]
            or e["auto_ref"] or e.get("callable")
            or edges(b, e["at"]) != [tuple(e["successor"])]):
        return
    c = call(b, w)
    if (not c or not c.written or c.written[-1] != "call" or c.block.get("call_source") != "Normal"
            or not c.target() or c.target() not in c.names() or c.site["macros"] or c.site["lowering"]
            or c.site["callsite"] != c.site["span"] or c.written[2] != c.written[3]
            or c.written[4] != b.owner or c.written[6] != c.written[0] or c.written[7] >= c.written[1]
            or any(not c.argument(k) or list(c.argument(k)[:2]) != v["span"]
                   for k, v in enumerate(c.block["arguments"]))
            or any(c.written_position(k) != (k, e["arity"]) for k in c.args)
            or only(k for k in b.kind["CallResult"] if b.site(k)["line"] == c.written[2]
                    and b.events[k]["callee"] == e["callee"]) != w):
        return
    return c


def receipt(b, c, extra=()):
    """One incoming arrow, and one glyph tied to the resolved token."""
    name = c.target()
    line = c.written[2]
    candidates = [t for t in b.lines[line] if t.m.role == "arrow" and t.m.symbols[0] == name
                  and t.m.endpoints[0] is None and t.m.endpoints[1] and not t.m.binding
                  and b.d.columns.get(t.m.endpoints[1], "").startswith("(temporary")]
    t = only(candidates)
    if not t:
        return
    m = t.m
    g = only(u.m for u in b.lines[line] if u.m.role == "fn" and u.m.endpoints == m.endpoints)
    if (m.column or m.handle or not g or not logo(c, g) or g.symbols != m.symbols
            or g.line != g.end or not g.hit or g.lane != m.lane or not b.d.on_branch(g)
            or b.d.stroke_lanes.get(g.id, g.lane) != g.lane):
        return
    fn = quote(name)
    explain = [r"[Tt]his temporary receives the value returned by " + fn + r"\.", *extra]
    brief = [r"[Tt]his temporary holds " + fn + r"’s result\.", *extra]
    hit = t.match(explain, brief)
    if not hit or any(span != [0, len(extra) + 1] for span in hit[1:]):
        return
    head = t.words[0][0][0]
    if (any(ws.count(ws[0]) != 1 or ws[0][0] != head or any(h for h, _ in ws[1:1 + len(extra)]) for ws in t.words)
            or not check_path(b, c.result, m, head)):
        return
    return m.endpoints[1], hit, head


def closing(b, i, h, line, lane, heads):
    """The two styles must also agree on the particular exit."""
    t = only(t for t in b.lines[line] if t.m.role == "dot" and t.m.handle == h and t.m.lane == lane)
    if not t:
        return
    hit = t.match(r"Rust drops this temporary here\.", r"[Tt]his temporary dropped\.")
    if not hit:
        return
    a, z = (seq[p][0] for seq, (p, _) in zip(t.words, hit[1:], strict=True))
    if (a == z and a in heads and check_path(b, i, t.m, a)
            and all(seq.count(seq[j]) == 1 for seq, (j, _) in zip(t.words, hit[1:], strict=True))):
        return hit


def comparison(b, c, i, mac):
    a, z = mac[2]
    w = c.result
    if (mac[1] != "assert_eq" or not a < c.written[0] < c.written[1] < z
            or b.d.source[a:c.written[0]].rstrip() != b"assert_eq!("
            or not b.d.source[c.written[1]:z].lstrip().startswith(b",")
            or not b.d.source[a:z].endswith(b")") or written_row(b, i) != c.written[2]):
        return
    k = only(q for q in b.kind["Assignment"] if macro_call(b, q) == mac
             and (agg := b.events[q].get("aggregate")) and agg["kind"] == "tuple" and agg["arity"] == 2)
    if k is None or b.events[k]["place"]["projection"]:
        return
    pair = inputs(b, k)
    if not pair or set(pair) != {0, 1}:
        return
    for read in pair.values():
        r = b.events[read]
        if (r["k"] != "Move" or not r["move_out"] or not r["copy_type"] or r["fields"]
                or r["place"]["projection"] or macro_call(b, read) != mac):
            return
    left, right = [side(b, k, p, pair[p], mac) for p in (0, 1)]
    if not left or not right or left[1:] != right[1:] or left[1] != "borrow" or left[0] == right[0]:
        return
    j, _, test = left
    q = b.events[j]
    p = b.events[w]["place"]
    store = issue_store(b, j)
    if (q["place"] != p or q["fields"] or q["loan"] is None or not same_loan(b, q)
            or store is None or issued(b, store) != j or reference(b, j) != store
            or q["store"] != b.events[pair[0]]["place"]
            or erased(b.events[pair[0]]["type"]) != "&" + b.v[p["local"]]["ty"]
            or b.definition(j) != w or not path_to(b, w, j) or not path_to(b, k, test)
            or b.users[p["local"]] != [j, i]):
        return
    t = b.events[test]
    if (t["k"] != "CallResult" or t["type"] != "bool" or not t["successor"] or macro_call(b, test) != mac):
        return
    live = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    if (not checked(b, t["at"][0]) or any(tuple(b.events[u]["at"]) not in live for u in (j, k, test))
            or tuple(t["successor"]) not in live or not checked(b, t["successor"][0])):
        return
    branch = t["successor"][0]
    yes = only(u for u in outcomes(b, b.events[i]["at"][0]) if u[:3] == ("bool", True, branch))
    if not yes or b.blocks[branch]["tested"] != t["place"] or not path_to(b, test, i, yes):
        return
    return [w, j, store, k, *pair.values(), test]


def assertion(b, c, i, n, mac):
    via = comparison(b, c, i, mac)
    if not via:
        return
    line = c.written[2]
    caption = "assert_eq! compares " + c.target() + "’s result by immutable reference on the left."
    first = receipt(b, c, [quote(caption)])
    if not first or first[2] or b.by_target[first[1][0]].m.lane:
        return
    h, hit, _ = first
    # The right-hand side may have the same type, site and exit.
    # The return caption, resolved token and left side specify a
    # unique CallResult even if both operands are plausible by type.
    options = b.d.temp_options.get(h, ())
    values = [j for body, l in options if body == b.body for j in b.defs[l]
              if b.events[j]["k"] == "CallResult" and b.events[j]["callee"] == b.events[c.result]["callee"]]
    if only(values) != c.result:
        return
    last = closing(b, i, h, line, "", {""})
    if last:
        b.record([i, n], [hit, last], "left comparison result destroyed after a successful assertion",
                 via=via, temporary_drop=c.result)


def run(b):
    for i in b.kind["DropSite"]:
        if b.reasons[i] or b.rows[i]["rule"]:
            continue
        mac = macro_call(b, i)
        if not mac or mac[1] != "assert_eq":
            continue
        pair = whole(b, i)
        if pair and (c := maker(b, pair[0])):
            assertion(b, c, i, pair[1], mac)
