"""Two-way loan end captions at the closing brace of an if without else.

The off-lane mark is later than the SwitchInt. Match its row to the
unique HIR test and to the MIR landing point for the implicit else.
The other target must carry this loan to an actual later region exit
inside the then-block, through the real edge of any pattern FalseEdge.
"""
from rv3_borrows import edge_matches, erased, issued
from rv3_end_origins import switch
from rv3_inventory import loc
from rv3_lending import receiver_chain
from rv3_link_branch_ends import decision, dual, names
from rv3_link_call_ends import continuous
from rv3_link_o_alternatives import explicit
from rv3_link_o_chaincuts import option
from rv3_link_o_dereferencing import receiver
from rv3_link_o_testends import denotation
from rv3_link_o_testlanes import holder, qualified
from rv3_link_possible import origin
from rv3_observe import only
from rv3_paths import check_path, cycle, outcomes, written_row


def caption(b, t, n, i, a, tail):
    m = t.m
    key = m.binding
    if (not key or not m.hit or m.role != "dot" or m.lane or m.endpoints != (m.handle, None)
            or m.line != m.end or m.line <= written_row(b, n) or b.d.stroke_lanes.get(m.id)
            or b.addressed.get(m.handle) != key or b.d.chosen.get(m.handle) != key
            or (key.start, key.stop) not in b.d.tokens[m.handle] or denotation(b, i, m) != key.name):
        return
    q = b.events[i]
    ref = q["store"]["local"]
    if (b.v[ref]["ty"] != "&" + b.v[key.local]["ty"] or b.events[a]["auto_ref"]
            or only(b.defs[ref]) != a or (suffix := holder(b, i, a)) is None):
        return
    sentence = "The immutable borrow of " + key.name + " ends" + tail
    if t.words != [[("", sentence)], [("", sentence)]]:
        return
    if suffix:
        if (explicit(b, i, m) and b.source(i) == "&" + key.name
                and only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                         and list(h[:2]) == b.site(i)["span"] and list(h[10:12]) == b.v[ref]["pattern"]["span"])):
            return []
        return
    # A receiver adjustment on a Vec is a different Ref from the one
    # on its slice. Require the concrete chain and the input to get.
    chain = receiver_chain(b, i, a)
    if not chain:
        return
    c, arg, via, ops = chain
    op = only(ops)
    if (arg != 1 or op is None or len(via) != 7 or not (cv := receiver(b, op))
            or cv.mutable or not cv.target.startswith("[") or c.target() != "get"
            or c.block.get("callee") != "core::slice::<impl [T]>::get"
            or not c.written or c.written[-1] != "method" or c.block.get("call_source") != "Normal"
            or not c.block["checked"] or c.block["targets"] != c.block["checked_targets"]
            or c.site != b.site(op) or c.block["arguments"][0] != b.site(i)
            or via[:4] != [i, a, cv.moved, op] or cv.first != i or cv.store != a):
        return
    j, w, u = via[4:]
    r = b.events[j]
    if (issued(b, w) != j or r["kind"] != "Shared" or not b.events[w]["auto_ref"]
            or r["place"] != dict(b.events[op]["place"], projection=["deref"])
            or r["at"] != b.events[op]["successor"] or b.site(j) != b.site(i)
            or c.args != {1: u} or b.definition(u) != w or not b.events[u]["move_out"]
            or b.events[u]["type"] != b.events[w]["type"] or erased(b.events[w]["type"]) != "&" + cv.target
            or erased(b.events[c.result]["type"]) != "std::option::Option<&" + cv.target[1:-1] + ">"):
        return
    return [*via[2:], c.result]


def fork(b, n, i):
    e = b.events[n]
    k = e["at"][0]
    bb = b.blocks[k]
    dest, offset = e["successor"]
    if (offset or cycle(b, k) or len(bb["targets"]) != 2 or bb.get("invalid")
            or bb["targets"] != bb["checked_targets"] or b.site(n)["lowering"]):
        return
    for z in (k, *(h[0] for h in bb["targets"])):
        v = b.blocks[z]
        if not v["real"] or not v["checked"] or v["cleanup"]:
            return
    other = only(j for j, start in bb["targets"] if j != dest and not start)
    if other is None:
        return
    fail = decision(b, k, dest)
    passed = decision(b, k, other)
    if (not fail or not passed or fail[1] != passed[1] or fail[0][:2] not in (("variant", "None"), ("bool", False))
            or not (rest := dual(b, i, n, *fail))):
        return
    case, (r, j) = fail
    read, test = b.events[r], b.events[j]
    positive = passed[0]
    tag = case[0] == "variant"
    if (bb["switch"] != ([["1", other]] if tag else [["0", dest]])
            or bb["otherwise"] != (dest if tag else other)
            or read["k"] != "Move" or not read["move_out"] or b.site(r) != b.site(n)
            or read["type"] != ("isize" if tag else "bool") or test["place"] != read["place"]
            or test["at"] != [k, e["at"][1] - 1] or test["successor"] is not None):
        return
    for z, branch in ((dest, case), (other, positive)):
        if (b.pred.get((z, 0)) != {tuple(e["at"])}
                or outcomes(b, z) != [*outcomes(b, k), branch]):
            return
    tail, more = rest
    future = more[-1]
    if (not continuous(b, i, future) or positive not in outcomes(b, b.events[future]["at"][0])
            or b.site(future)["macros"] or b.site(future)["span"] != b.site(future)["callsite"]):
        return
    return case, positive, tail, more


def closing(b, n, m, case, positive, future):
    x, y = b.site(n)["span"]
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if"
               and h[11] <= x < y <= h[12] and h[3] == m.line)
    if (not leg or leg[6] or leg[7:11] not in b.d.hir["if"] or (leg[1], leg[3]) != (leg[8], leg[10])
            or not leg[7] < leg[11] < leg[12] < leg[0] < leg[1]
            or b.d.legs.get((b.owner, str(leg[5]) + ".0")) != leg[:4] + leg[7:]
            or any(h[4:6] == leg[4:6] and h[6] for h in b.d.hir["leg"])
            or b.d.source[leg[1] - 1:leg[1]] != b"}" or not check_path(b, n, m, "", edge=case)):
        return
    left, right = b.site(future)["span"]
    site = b.sites[loc(b.events[n]["successor"])]
    if (not leg[0] <= left < right <= leg[1] or site["line"] != m.line or site["macros"]
            or site["span"] != site["callsite"] or site["span"] not in ([leg[1], leg[1]], [leg[1] - 1, leg[1]])):
        return
    k = positive[3]
    arm = b.blocks[k]
    if case[0] == "variant":
        body = only(arm["targets"])
        inputs = option(b, n, case, leg[11:15])
        if (not body or body[1] or arm["end"] != [k, 0] or not inputs
                or arm["checked_targets"] != [body, b.events[n]["successor"]]
                or b.pred.get(tuple(body)) != {(k, 0)} or b.events[inputs[-2]]["at"][0] != body[0]
                or b.events[future]["at"] != b.blocks[body[0]]["end"]
                or b.sites[loc((k, 0))] != b.site(n)):
            return
        return inputs
    steps = qualified(b, n, case)
    if not steps or leg[11:13] != (x, y) or b.events[future]["at"] != arm["end"]:
        return
    read, test, u = steps
    src = b.events[u]
    if (src["ordinal"] == 0 and b.v[src["place"]["local"]]["arg"] and b.site(u) == b.site(test) == b.site(n)
            and b.events[test]["op"] == "Use" and arm["targets"] == arm["checked_targets"]):
        return steps


def run(b):
    if not b.d.hir["if"]:
        return
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        l = e["place"]["local"]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or e["place"]["projection"]
                or not switch(b, n) or not b.root(l) or not any(" and continues " in t.m.words[0]
                                                               for t in b.participants[l])):
            continue
        i = only(j for j in b.kind["Borrow"] if edge_matches(b, j, n))
        if (i is None or b.events[i]["kind"] != "Shared" or "" not in names(b, i, n)
                or not (base := origin(b, i, n)) or not continuous(b, i, n) or not (test := fork(b, n, i))):
            continue
        case, yes, tail, more = test
        result = only((t, route, steps) for t in b.participants[l]
                      if (route := caption(b, t, n, i, base[1], tail)) is not None
                      and (steps := closing(b, n, t.m, case, yes, more[-1])))
        if result:
            t, route, steps = result
            b.record([n], [(t.target, [0, 1], [0, 1])], "loan ends on the implicit else and continues inside the if",
                     via=list(dict.fromkeys([*base, *route, *steps, *more])),
                     rows={t.m.line: "implicit else on the closing brace of this HIR if"})
