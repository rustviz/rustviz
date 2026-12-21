"""The next slice iterator borrows the vector after the first reaches None.

Check the two distinct while-let receivers, each option switch and both
DerefMut chains. The caption names just the fresh borrow. The implicit
assignments, adjustments and moves belong to its proof.
"""
from collections import namedtuple

from rv3_borrows import edge_matches, issued
from rv3_contact import on_site
from rv3_link_call_ends import continuous
from rv3_link_issuance import subject
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_readargs import identical
from rv3_link_o_whilecuts import dispatch, loop_for, some, source
from rv3_link_prepared_refs import anchored
from rv3_link_reused_fields import read
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import cycle, named_next, outcomes, written_row


Test = namedtuple("Test", "local token loop init result discriminant via")


def tested(b, i, n):
    end = b.events[n]
    issue = b.events[i]
    if (not edge_matches(b, i, n) or end["imaginary"] or contrary(b, n) or not continuous(b, i, n)
            or not (proof := dispatch(b, n))):
        return
    ph, yes, switch, disc = proof
    loop = loop_for(b, switch, disc)
    step = ph.invoke.result
    if (not loop or not (out := named_next(b, yes)) or out[2] != step
            or not (item := some(b, i, step, yes, switch, disc))
            or not (chain := source(b, i, ph, item[0]))):
        return
    steps, token = chain
    if len(steps) != 9 or steps[0] != i:
        return
    _, a, arg, adjusted, ticket, tmp, active, sent, result = steps
    issuer = b.events[result]
    local = issuer["place"]["local"]
    if (out[1] != local or issue["kind"] != "Mut { kind: Default }" or issued(b, a) != i
            or b.events[a]["auto_ref"] or b.events[adjusted]["callee"] != "std::ops::DerefMut::deref_mut"
            or issuer["callee"] != "core::slice::<impl [T]>::iter_mut"
            or not all(b.events[j]["k"] == "Move" and b.events[j]["move_out"]
                       and not b.events[j]["copy_type"] for j in (arg, sent, ph.move))):
        return
    # No unchecked successor at either call, next() or the arm split.
    for j in (adjusted, result, step, switch):
        e = b.events[j]
        block = b.blocks[e["at"][0]]
        if (not block["checked"] or not block["real"] or block["cleanup"]
                or not block["targets"] or block["checked_targets"] != block["targets"]
                or block["end"] != e["at"]):
            return
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and h[:2] == tuple(b.site(result)["span"]))
    if (not init or init[6:] != only(h for h in b.d.hir["let"] if h == init[6:])
            or b.v[local]["source"]["span"] != list(init[10:12]) or init[7] > loop[0]
            or not only(h for h in b.d.hir["while_pattern"]
                        if h[:2] == tuple(b.site(switch)["span"]) and h[4:] == loop[:4])):
        return
    via = [*steps, *ph.cuts(), step, switch, disc, *item[1], n]
    return Test(local, token, loop, init, result, disc, via)


def receipt(b, i, token, result):
    event = b.events[i]
    l = event["place"]["local"]
    line = written_row(b, i)
    row = [t for t in b.participants[l] if t.m.line == line]
    point, call = (only(t for t in row if t.m.role == role) for role in ("dot", "call"))
    if not point or not call or not dot(b, i, point.m):
        return
    name = b.root(l)
    hits = []
    for t in (point, call):
        m = t.m
        if (not m.hit or m.end != line or m.lane or b.d.stroke_lanes.get(m.id)
                or not binding(b, m.binding, l) or not anchored(b, m)
                or m.column != b.d.columns.get(m.handle) or m.column != name
                or m.symbols[1] or m.symbols[0].partition("@")[0] != name
                or token not in b.d.tokens.get(m.handle, ()) or not on_site(b, result, m)
                or subject(b, i, m, roles=(m.role,)) != name):
            return
        hit = read(t, "After the loop ends on None, ", [f"iter_mut borrows {name} mutably."],
                   [f"mutable borrow of {name} for iter_mut."])
        if not hit:
            return
        hits.append(hit)
    if identical(b, hits[0]):
        return hits


def run(b):
    if not any("After the loop ends on None, iter_mut " in t.m.words[0] for t in b.target):
        return
    for i in b.kind["Borrow"]:
        e = b.events[i]
        bb = e["at"][0]
        if (b.rows[i]["rule"] or b.reasons[i] or e["place"]["projection"] or e["fields"]
                or e["kind"] != "Mut { kind: Default }" or e["loan"] is None or cycle(b, bb)):
            continue
        branch = only(outcomes(b, bb))
        if not branch or branch[:2] != ("variant", "None") or branch[3] != bb:
            continue
        prev = b.blocks[branch[2]]["end"]
        n = only(j for j in b.peers(prev, "LoanEnd") if b.events[j]["place"] == e["place"]
                 and b.events[j]["successor"] == [bb, 0] and not b.rows[j]["rule"])
        if n is None or b.pred[(bb, 0)] != {tuple(prev)}:
            continue
        old = only(j for j in b.kind["Borrow"] if edge_matches(b, j, n))
        last = only(j for j in b.kind["LoanEnd"] if not b.rows[j]["rule"] and edge_matches(b, i, j))
        if (old is None or last is None or b.events[old]["loan"] == e["loan"]
                or not (a := tested(b, old, n)) or not (z := tested(b, i, last))):
            continue
        if (a.local == z.local or a.token == z.token or a.loop[1] > z.init[6]
                or a.discriminant != branch[4]
                or not (hits := receipt(b, i, z.token, z.result))):
            continue
        b.record([i], hits, "fresh iterator borrows the vector after the prior loop reaches None",
                 via=[*a.via, *z.via[1:]])
