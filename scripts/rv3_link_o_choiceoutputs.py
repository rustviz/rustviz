"""A conditional tail reborrows the selected parameter for its caller.

Follow that arm's mutable reference through the common temporary to
the return slot. The caption names the reborrow through the parameter.
It does not describe the additional loans of compiler temporaries.
"""
from rv3_borrows import erased, issue_store, issued
from rv3_contact import on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_branch_ends import decision
from rv3_link_caller_edges import predicate
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_caller import token
from rv3_link_o_guardfallback import checked
from rv3_link_o_subscripts_outputs import cuts
from rv3_link_reused_fields import read
from rv3_link_tandem_derefs import receiver
from rv3_observe import LEND, READS, only
from rv3_paths import check_path, outcomes, written_row


def argument(b, l, span):
    v = b.v[l]
    site = v["source"]
    p = dict(local=l, projection=[])
    n = only(b.peers([0, 0], "Parameter", p))
    if (not l or not v["arg"] or v["guard_ref"] or not v["user"] or b.defs[l] or n is None
            or not b.root(l) or site["macros"] or site["span"] != site["callsite"]
            or not resolved_use(b, l, span, True)
            or not only(h for h in b.d.hir["parameter"] if h[4:] == (b.owner, l - 1)
                        and list(h[:2]) == site["span"])):
        return
    return n


def method(b, j, what, ty):
    c = receiver(b, j, what)
    if not c:
        return
    e = b.events[c.first]
    p = e["place"]
    l = p["local"]
    arg = argument(b, l, b.site(c.first)["span"])
    if (arg is not None and p["projection"] == ["deref"] and e["loan"] is not None
            and b.v[l]["ty"] == "&mut " + ty and erased(b.events[c.store]["type"]) == "&" + ty
            and b.source(j) == b.root(l) + "." + what.split("::")[-1] + "()"):
        return [arg, *c.steps()]


def condition(b, switch, writer):
    e = b.events[writer]
    w = b.events[switch]
    test = predicate(b, writer, switch)
    if (not test or w["k"] != "Move" or w["ordinal"] or not w["move_out"] or not w["copy_type"]
            or w["type"] != "bool" or e["type"] != "bool" or b.definition(switch) != writer
            or b.site(switch) != b.site(writer) or b.site(writer)["lowering"]):
        return
    source = b.source(writer)
    if e["op"] == "Use" and len(test) == 2:
        inp = b.events[test[1]]
        l = inp["place"]["local"]
        arg = argument(b, l, b.site(writer)["span"])
        if (arg is not None and source == b.root(l) and inp["ordinal"] == 0 and inp["op"] == "Use"
                and e["at"] == [w["at"][0], w["at"][1] - 1]):
            return f"When {source} is true, ", "In the else branch, ", [arg, *test, switch]
    if e["op"] == "Call" and e["successor"] == w["at"]:
        via = method(b, writer, "std::option::Option::<T>::is_some", "std::option::Option<std::string::String>")
        if via:
            return f"When {source} is true, ", f"When {source} is false, ", [*via, switch]
    if e["op"] != "Operator" or e["operator"] != "Gt" or e["at"] != [w["at"][0], w["at"][1] - 1]:
        return
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and list(h[:2]) == b.site(writer)["span"]
              and h[-1] == "binary")
    uses = sorted(b.peers(e["at"], READS), key=lambda i: b.events[i]["ordinal"])
    if not op or len(uses) != 2:
        return
    via = []
    for ordinal, i in enumerate(uses):
        m = b.events[i]
        j = b.definition(i)
        if (j is None or m["ordinal"] != ordinal or m["k"] != "Move" or not m["move_out"] or not m["copy_type"]
                or m["op"] != "Operator" or m["type"] != "usize" or b.events[j]["type"] != m["type"]
                or b.site(i) != b.site(writer) or tuple(b.site(j)["span"]) != (op[10:12] if ordinal else op[6:8])
                or not (call := method(b, j, "std::string::String::len", "std::string::String"))):
            return
        via.extend([*call, i])
    return f"When {source}, ", "In the else branch, ", [*via, writer, switch]


def reborrow(b, n):
    """Check a new mutable Ref, including the store to _0 if present."""
    q = b.events[n]
    slot = q["store"]["local"]
    a = issue_store(b, n)
    if (a is None or issued(b, a) != n or only(b.peers(q["at"], LEND)) != n
            or q["kind"] != "Mut { kind: Default }" or q["loan"] is None or q["fields"]
            or q["place"]["projection"] != ["deref"] or q["store"]["projection"]
            or b.raw["loans"][q["loan"]].get("activate") or not includes(b, n, n)
            or slot and reference(b, n) != a):
        return
    w = b.events[a]
    s = b.site(n)
    if (not w["auto_ref"] or w["unsize_slice"] or w["successor"] is not None or w["fields"]
            or w["constant"] or w["input"] or s != b.site(a) or s["macros"] or s["lowering"]
            or s["span"] != s["callsite"] or erased(w["type"]) != b.v[0]["ty"]):
        return
    for l in (slot, q["place"]["local"]):
        v = b.v[l]
        if (not v["ref"] or v["immutable_ref"] or v["copy_type"] or v["guard_ref"]
                or v["ty"] != b.v[0]["ty"] or not v["ty"].startswith("&mut ")):
            return
    return a


def tail(b, out):
    e = b.events[out]
    place = e["place"]["local"]
    k = e["at"][0]
    bb = b.blocks[k]
    put = reborrow(b, out)
    a = only(b.defs[place])
    if (put is None or a is None or not b.scratch(place) or only(b.users[place]) != out
            or not checked(b, k) or bb["targets"] or bb["checked_targets"] or outcomes(b, k)
            or only(b.defs[0]) != put or b.v[0]["arg"] or b.v[0]["user"] or not b.reaches(a, out)
            or (joint := issued(b, a)) is None or reborrow(b, joint) != a or b.site(out) != b.site(joint)
            or b.events[joint]["at"] != [k, 0] or not includes(b, joint, out)):
        return
    slot = b.events[joint]["place"]["local"]
    if not b.scratch(slot) or only(b.users[slot]) != joint or len(b.defs[slot]) != 2:
        return
    incoming = {}
    for w in b.defs[slot]:
        i = issued(b, w)
        if i is None or reborrow(b, i) != w or not includes(b, i, joint):
            return
        arm = b.events[i]["at"][0]
        block = b.blocks[arm]
        if (arm in incoming or not checked(b, arm) or block["targets"] != [[k, 0]]
                or block["targets"] != block["checked_targets"] or b.events[w]["type"] != b.events[b.defs[slot][0]]["type"]):
            return
        incoming[arm] = i, w
    if b.pred.get((k, 0)) == {tuple(b.blocks[h]["end"]) for h in incoming}:
        return incoming, [joint, a, out, put]


def selection(b, incoming, out):
    """Resolve both real successors and the HIR arm containing each write."""
    span = b.site(out)["span"]
    legs = sorted(h for h in b.d.hir["leg"] if h[4] == b.owner and list(h[7:9]) == span)
    if (len(legs) != 2 or legs[0][5] != legs[1][5] or legs[0][11:13] != legs[1][11:13]
            or [(h[6], h[-1]) for h in legs] != [(0, "if"), (1, "else")]):
        return
    outcomes_by_arm = [only(outcomes(b, side)) for side in incoming]
    if not all(outcomes_by_arm) or len({case[2] for case in outcomes_by_arm}) != 1:
        return
    k = outcomes_by_arm[0][2]
    block = b.blocks[k]
    if (not checked(b, k) or outcomes(b, k) or block["targets"] != block["checked_targets"]
            or len(block["targets"]) != 2 or len(block.get("switch", ())) != 1):
        return
    yes = block.get("otherwise")
    (value, no), = block["switch"]
    if value != "0" or {yes, no} != set(incoming):
        return
    path = []
    proof = None
    for leg, side in zip(legs, (yes, no), strict=True):
        i, w = incoming[side]
        x, y = b.site(i)["span"]
        step = decision(b, k, side)
        case = "bool", side == yes, k, side, None
        if (outcomes(b, side) != [case] or not step or step[0] != case or proof and proof != step[1]
                or b.pred.get((side, 0)) != {tuple(block["end"])} or not leg[0] < x < y < leg[1]
                or b.d.source[leg[0]:x].strip() != b"{" or b.d.source[y:leg[1]].strip() != b"}"):
            return
        proof = step[1]
        path.append((i, w))
    if list(legs[0][11:13]) != b.site(proof[1])["span"] or not (info := condition(b, *proof)):
        return
    return path, info


def arrows(b, n, head):
    e = b.events[n]
    l = e["place"]["local"]
    for t in b.overlays[0, l]:
        m = t.m
        name = token(b, n, m)
        if (not name or not m.hit or m.role != "arrow" or m.binding or m.column or m.lane
                or m.line != m.end or b.d.stroke_lanes.get(m.id) or m.endpoints[1] is not None
                or m.symbols[1] != "caller" or not on_site(b, n, m) or not check_path(b, n, m, head)
                or name != b.source(n) or not b.d.on_branch(m)):
            continue
        hdr = only(h for h in b.d.marks if h.role == "header" and h.handle == m.endpoints[0])
        if (not hdr or not hdr.hit or hdr.binding != b.binding(m, m.endpoints[0])
                or hdr.column != name or hdr.symbols != (m.symbols[0], "")):
            continue
        desc = f"a mutable reborrow through {name}."
        ending = ["Tracking through the temporary ends before return.", "The reference stays valid."]
        if read(t, head, ["this function returns " + desc, *ending], ["the caller receives " + desc, *ending]):
            # The cut concerns the scratch slot. Only the first sentence
            # states the borrow through the selected parameter.
            yield t.target, [0, 1], [0, 1]


def run(b):
    if b.raw["kind"] not in ("Fn", "AssocFn") or not b.v[0]["ty"].startswith("&mut "):
        return
    final = only(b.defs[0])
    out = issued(b, final) if final is not None else None
    if out is None or not (route := tail(b, out)) or not (match := selection(b, route[0], out)):
        return
    ends = cuts(b, route[1])
    if not ends or len(ends) != 2:
        return
    terminal = tuple(b.events[ends[-1]]["successor"])
    path, (yes, no, via) = match
    for (i, a), head in zip(path, (yes, no), strict=True):
        local = b.events[i]["place"]["local"]
        n = i
        if b.scratch(local):
            g = only(b.defs[local])
            if (g is None or (n := issued(b, g)) is None or reborrow(b, n) != g
                    or not b.reaches(g, i) or only(b.users[local]) != i or not includes(b, n, i)
                    or b.site(n) != b.site(i) or b.events[n]["at"][0] != b.events[i]["at"][0]):
                continue
        l = b.events[n]["place"]["local"]
        arg = argument(b, l, b.site(n)["span"])
        if (arg is None or b.reasons[n] or b.rows[n]["rule"] or contrary(b, n)
                or not includes(b, n, out) or written_row(b, n) != written_row(b, out)
                or any(terminal not in region_points(b.raw["indexed"].get(str(b.events[j]["region"]), ""))
                       for j in {n, i, route[1][0]})):
            continue
        hit = only(arrows(b, n, head))
        if hit:
            support = [arg, *via, issue_store(b, n), *(j for pair in path for j in pair if j != n),
                       *route[1], *ends]
            b.record([n], [hit], "selected parameter reborrowed through this arm for the caller",
                     via=list(dict.fromkeys(support)))
