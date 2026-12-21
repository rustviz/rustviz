"""Read a loan of an unnamed value through the consumer's normal return.

The input is the independent MIR export, not a product receipt. A
reference or its adjusted argument can remain live after the call.
Require both the indexed issuer and actual last normal edge. Do not
credit any adjustment, cast or activation from a sentence about &.
"""
from dataclasses import dataclass

from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued, issue_store
from rv3_calls import call
from rv3_destruction import single_runtime
from rv3_link_call_ends import continuous
from rv3_observe import LEND, only
from rv3_paths import written_row


@dataclass
class Input:
    maker: int
    issue: int
    store: int
    end: int
    local: int
    how: str
    final: int
    name: str
    slot: int
    count: int
    style: str
    ids: tuple
    via: tuple


def end(b, i):
    """Ignore cleanup legs. Check the export and the NLL range separately."""
    e = b.events[i]
    n = only(n for n in b.kind["LoanEnd"] if edge_matches(b, i, n))
    if n is None or not continuous(b, i, n):
        return
    if e["loan"] is not None:
        k = e["loan"]
        if (not 0 <= k < len(b.raw["loans"])
                or only(u for t in LEND for u in b.kind[t] if b.events[u]["loan"] == k) != i
                or only(u for u in b.kind["LoanEnd"] if b.events[u]["loan"] == k
                        and not b.events[u].get("imaginary")) != n):
            return
    return n


def ref(b, i):
    q = b.events[i]
    p = q["store"]
    a = issue_store(b, i)
    if (a is None or p["projection"] or not b.scratch(p["local"])
            or only(b.defs[p["local"]]) != a or b.site(a) != b.site(i)
            or b.events[a]["successor"] is not None or q["loan"] is None
            or issued(b, a) != i or b.raw["loans"][q["loan"]].get("activate") is not None):
        return
    return a


def maker_of(b, i):
    q = b.events[i]
    l = q["place"]["local"]
    j = b.definition(i)
    p = b.v[l]
    if (j is None or b.events[j]["k"] == "CallResult" and not consistent(b, (j,))
            or q["place"]["projection"] or p["ref"] or not b.scratch(l)
            or sole(b, j) != i or b.events[j]["place"] != q["place"]
            or erased(b.events[j]["type"]) != p["ty"] or p["source"]["callsite"] != b.site(j)["callsite"]
            or q["fields"]):
        return
    return j


def argument(b, j, operand):
    m = b.events[operand]
    c = call(b, operand)
    pos = m.get("ordinal")
    if (not c or not pos or c.args.get(pos) != operand or b.definition(operand) != j
            or m["k"] != "Move" or m["op"] != "Call" or not m["move_out"]
            or m["type"] != b.events[j]["type"] or m["place"] != b.events[j]["place"]):
        return
    return c, pos


def written(b, c, pos, style, span):
    app = c.written
    if (not app or app[-1] != style or app[2] != app[3] or not 1 <= pos <= app[-2]
            or c.block.get("call_source") != "Normal" or b.events[c.result].get("callable")
            or c.target() not in c.names() or c.site["macros"] or c.site["span"] != c.site["callsite"]
            or app[-2] != len(c.block["arguments"]) or not c.argument(pos - 1)
            or c.argument(pos - 1)[:2] != tuple(span) or not app[0] <= span[0] < span[1] <= app[1]
            or c.block["arguments"][pos - 1]["callsite"] != span):
        return False
    if style == "call":
        return c.written_position(pos) == (pos, app[-2]) and c.block["arguments"][pos - 1]["span"] == span
    return pos == app[-2] == 1 and c.block.get("method") and c.function == c.target()


def adjusted(b, a, n, how):
    """Proof for the unique *reborrow*, including two-phase activation."""
    q = b.events[a]
    t = sole(b, a, LEND)
    if t is None:
        return
    u = b.events[t]
    if (u["place"] != dict(local=q["place"]["local"], projection=["deref"])
            or u["fields"] or u["store"]["projection"] or b.site(t) != b.site(a)):
        return
    j = issue_store(b, t)
    e = end(b, t)
    if (j is None or e is None or any(b.events[e][k] != b.events[n][k] for k in ("at", "successor"))
            or b.site(t) != b.site(j) or erased(b.events[j]["type"]) != erased(q["type"])
            or b.v[u["store"]["local"]]["ty"] != erased(q["type"])):
        return
    m = sole(b, j, {"Move"})
    delivery = m is not None and argument(b, j, m)
    if not delivery:
        return
    c, pos = delivery
    proof = [t, j, m, e]
    if how == "immutably":
        if u["k"] != "Borrow" or u["kind"] != "Shared" or u["loan"] is not None or issued(b, j) != t:
            return
    else:
        k = u["loan"]
        if (u["k"] != "Reservation" or u["kind"] != "Mut { kind: TwoPhaseBorrow }" or k is None
                or b.raw["loans"][k].get("activate") != b.events[m]["at"]):
            return
        phase = only(v for v in b.kind["Activation"] if b.events[v]["loan"] == k)
        if (phase is None or b.events[phase]["at"] != b.events[m]["at"]
                or b.events[phase]["place"] != u["place"]):
            return
        proof.append(phase)
    return c, pos, proof


def address(b, i, child):
    site = b.site(i)
    a, z = site["span"]
    inner = b.site(child)["callsite"]
    mode = b.events[i]["kind"]
    token = b.d.source[a:inner[0]].strip()
    if (not site["macros"] and site["span"] == site["callsite"] and a < inner[0] < inner[1] == z
            and token == (b"&" if mode == "Shared" else b"&mut")
            and only(h for h in b.d.hir["address"] if h[4] == b.owner
                     and h[:2] == (a, z) and h[2] == h[3] == site["line"])):
        return [a, z]


def redirected(b, via, span, n):
    """The borrow can extend across the return of the first function.

    Prove which result is reborrowed. Do not conclude that it points
    into the original or that the visible caller received a String.
    """
    src = b.events[via.result]
    if (via.args.keys() != {1} or src["arity"] != 1 or not src["successor"]
            or src["place"]["projection"] or not b.v[src["place"]["local"]]["immutable_ref"]
            or not b.reaches(via.result, n)):
        return
    next_call = adjusted(b, via.result, n, "immutably")
    if not next_call:
        return
    c, pos, proof = next_call
    if via.block["callee"] == "std::ops::Deref::deref":
        if via.site["span"] != span or not written(b, c, pos, "call", span):
            return
    elif not written(b, via, 1, "call", span) or not written(b, c, pos, "method", via.site["span"]):
        return
    return c, [via.result, *proof]


def array(b, maker, a, moved):
    m = b.events[moved]
    assign = only(b.peers(m["at"], "Assignment"))
    agg = b.events[maker].get("aggregate")
    if (not agg or agg["kind"] != "array" or not agg["arity"]
            or m["ordinal"] != 0 or not m["move_out"] or m["type"] != b.events[a]["type"]
            or b.definition(moved) != a or assign is None or b.site(assign) != b.site(a)):
        return
    cast = b.events[assign]
    if (cast["op"] != "Cast" or not cast.get("unsize_ref") or not erased(cast["type"]).startswith("&[")
            or erased(m["type"]) != erased(cast["type"])[:-1] + f"; {agg['arity']}]"
            or not only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[-2:] == ("array", agg["arity"])
                        and list(h[:2]) == b.site(maker)["span"])):
        return
    sent = sole(b, assign, {"Move"})
    if sent is not None:
        return assign, sent


def input_chain(b, i):
    q = b.events[i]
    l = q["place"]["local"]
    maker = maker_of(b, i)
    a, n = ref(b, i), end(b, i)
    if (a is None or n is None or maker is None
            or b.v[q["store"]["local"]]["ty"] != ("&" if q["kind"] == "Shared" else "&mut ") + b.v[l]["ty"]):
        return
    last = b.events[n]
    final = call(b, n)
    if (not final or not final.written or not last["successor"]
            or last["successor"] != b.events[final.result]["successor"]
            or any(written_row(b, j) != written_row(b, n) for j in (i, maker, a, final.result))):
        return
    how = "immutably" if q["kind"] == "Shared" else "mutably"
    j = sole(b, a)
    # The unnamed reference store is evidence, not a separate transfer claim.
    ids = [i, n]
    via = [maker, a, final.result]
    if j is None:
        return
    r = b.events[j]
    if r["k"] == "Move":
        if how != "immutably" or b.site(i)["callsite"] != b.site(maker)["callsite"]:
            return
        if r["op"] == "Cast":
            pair = array(b, maker, a, j)
            if not pair:
                return
            into, moved = pair
            via.extend([j, into])
            style = "slice"
        elif r["op"] == "Call":
            into, moved = a, j
            style = "receiver"
        else:
            return
        sent = argument(b, into, moved)
        if (not sent or sent[0].result != final.result
                or not written(b, final, sent[1], "method", b.site(i)["callsite"])):
            return
        slot = sent[1]
        via.append(moved)
    elif r["k"] in LEND:
        span = address(b, i, maker)
        if not span:
            return
        h, style = a, "direct"
        if r["place"] == q["store"]:
            if how != "immutably" or r["kind"] != "Shared":
                return
            span, h, k = address(b, j, i), ref(b, j), end(b, j)
            if (not span or h is None or k is None or b.definition(j) != a
                    or any(b.events[k][key] != last[key] for key in ("at", "successor"))):
                return
            ids.extend([j, k])
            via.append(h)
            style = "double"
        chain = adjusted(b, h, n, how)
        if not chain:
            return
        use, slot, trace = chain
        via.extend(trace)
        if use.result == final.result:
            if not written(b, final, slot, "call", span):
                return
        else:
            if style != "direct" or how != "immutably" or slot != 1:
                return
            arrival = redirected(b, use, span, n)
            if not arrival or arrival[0].result != final.result:
                return
            style = "through"
            via.extend(arrival[1])
    else:
        return
    return Input(maker, i, a, n, l, how, final.result, final.target(), slot, final.written[-2],
                 style, tuple(ids), tuple(via))


def drop(b, v):
    p = b.events[v.issue]["place"]
    site = only(u for u in b.kind["DropSite"] if b.events[u]["place"] == p)
    if site is None or not b.reaches(v.end, site):
        return
    run = single_runtime(b, site)
    if (run is None or b.events[site]["place"] != p or b.events[run]["place"] != p
            or not b.v[v.local]["needs_drop"] or written_row(b, site) != written_row(b, v.end)):
        return
    return site, run


def consistent(b, via):
    """Recheck the producer as well as the call causing the endpoint."""
    return all((block := b.blocks[e["at"][0]])["checked"] and block["real"] and not block["cleanup"]
               and block["targets"] == block["checked_targets"] and e["callee"] == block.get("callee")
               and (c := call(b, k)) and c.result == k
               for k in via if (e := b.events[k])["k"] == "CallResult")
