"""The failed Option test of a short-circuiting condition.

A failure dot can sit at the fork beside the next operand, or at
the entry of the written else. Resolve the && tree and both legs,
then check the actual ordered switches and the path into that else.
Only a separate, later region exit can support "continues for Some".
"""
from rv3_borrows import erased, issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import anchors, resolved_use
from rv3_end_origins import switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, dual, names, unique
from rv3_link_call_ends import continuous
from rv3_link_o_alternatives import explicit
from rv3_link_o_fallthrough import surrounds
from rv3_link_o_testends import denotation, extraction
from rv3_link_o_testlanes import holder, qualified
from rv3_link_o_projections import binding
from rv3_link_offers import member
from rv3_link_possible import origin
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_receipts import inputs


def operands(b, condition):
    """Peel only HIR binary nodes joining the initial let operands."""
    parts = []
    left = condition
    while not any(h[4] == b.owner and h[:4] == left for h in b.d.hir["test"]):
        op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[:4] == left and h[-1] == "binary")
        if (not op or op[6] != left[0] or op[11] != left[1] or not op[6] < op[7] < op[10] < op[11]
                or b.d.source[op[7]:op[10]].strip() != b"&&"):
            return
        parts.append(op[10:14])
        left = op[6:10]
    if parts:
        return [left, *reversed(parts)]


def legs(b, m):
    path = m.lane.split("/")
    node, _, choice = path[-1].partition(".")
    if choice != "1" or not b.d.on_branch(m) or b.d.stroke_lanes.get(m.id) != m.lane:
        return
    pair = []
    for k, role in enumerate(("if", "else")):
        leg = b.d.legs.get((b.owner, f"{node}.{k}"))
        if (k == 1 and leg is None and not any(h[4] == b.owner and str(h[5]) == node and h[6]
                                                for h in b.d.hir["leg"])):
            pair.append(None)
            continue
        if (not leg or leg[-1] != role
                or not only(h for h in b.d.hir["leg"] if h[4] == b.owner and str(h[5]) == node
                            and h[6] == k and h[:4] + h[7:] == leg)):
            return
        pair.append(leg)
    yes, no = pair
    if (yes[4:8] not in b.d.hir["if"] or yes[9] > yes[0] or not surrounds(b, path[:-1], yes[4:6])
            or no and (yes[4:12] != no[4:12] or yes[1] >= no[0] or no[1] != yes[5])
            or not no and (yes[1], yes[3]) != (yes[5], yes[7])):
        return
    if parts := operands(b, yes[8:12]):
        return yes, no, path[:-1], parts


def into_else(b, n, yes, no):
    """After a failed pattern allow only closing-brace cleanup before else."""
    pt = tuple(b.events[n]["successor"])
    seen = set()
    while pt not in seen:
        bb = b.blocks[pt[0]]
        site = b.sites.get(loc(pt))
        if not bb["real"] or bb["cleanup"] or not site:
            return False
        x, y = site["callsite"]
        if not no:
            return (not site["macros"] and (x, y) == (yes[5], yes[5]) and site["span"] == [x, y]
                    and site["line"] == yes[7])
        if no[0] <= x < y <= no[1]:
            return True
        if (site["macros"] or (x, y) not in ((yes[1] - 1, yes[1]), (0, 0))
                or any(b.events[u]["k"] not in ("ScopeEnd", "DropSite", "RuntimeDrop") for u in b.at[loc(pt)])):
            return False
        seen.add(pt)
        pt = only(edges(b, list(pt)))
        if not pt:
            return False
    return False


def option(b, n, case, operand):
    """Resolve both tags and the transfer out of Some on the positive edge."""
    k = case[2]
    block = b.blocks[k]
    if (not block["real"] or block["cleanup"] or case[0] != "variant"
            or len(block["targets"]) != 2 or block["checked_targets"] != block["targets"]
            or not (proof := qualified(b, n, case))):
        return
    read, disc = proof[:2]
    test = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[:4] == operand
                and h[6:8] == tuple(b.site(read)["span"]) and h[10:12] == tuple(b.site(disc)["span"]))
    if (not test or any(b.site(j)["lowering"] for j in proof)
            or b.events[read]["k"] != "Move" or b.events[read]["at"] != block["end"]):
        return
    variants = b.events[disc]["variants"]
    if [(v["index"], v["name"], v["tag"], v["arity"]) for v in variants] != [(0, "None", "0", 0), (1, "Some", "1", 1)]:
        return
    tags = {}
    for dest, offset in block["targets"]:
        other = decision(b, k, dest)
        if (offset or not other or other[1] != [read, disc] or not b.blocks[dest]["real"]
                or b.blocks[dest]["cleanup"]):
            return
        tags[other[0][1]] = other[0]
    if set(tags) != {"Some", "None"} or case != tags.get(case[1]):
        return
    p = b.events[disc]["input"]
    ty = b.v[p["local"]]["ty"]
    if p["projection"] == ["deref"]:
        ty = ty.removeprefix("&").removeprefix("mut ")
    if not ty.startswith("std::option::Option<"):
        return
    step = only(got for a in b.kind["Assignment"] if test[6] <= b.site(a)["span"][0] < b.site(a)["span"][1] <= test[7]
                and (got := extraction(b, a, test[6:8], tags["Some"])))
    if not step:
        return
    a, u = step
    q = b.events[u]
    w = b.events[a]
    dst = w["place"]["local"]
    key = b.d.by_definition.get((b.body, *b.site(a)["span"]))
    if (not key or key.local != dst or key.name != b.root(dst)
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == (key.start, key.stop) and h[-1] == key.name)
            or q["place"] != dict(p, projection=[*p["projection"], {"downcast": 1}, {"field": 0}])):
        return
    value = erased(w["type"])
    if q["k"] == "Borrow":
        prefix = "&" if q["kind"] == "Shared" else "&mut "
        if (issued(b, a) != u or q["store"] != w["place"] or not value.startswith(prefix)
                or not p["projection"] or b.v[p["local"]]["ty"] != prefix + ty):
            return
        value = value[len(prefix):]
    elif (q["k"] not in ("Copy", "Move") or (q["k"] == "Copy") != q["copy_type"]
          or q["op"] != "Use" or q["ordinal"] or w["op"] != "Use"):
        return
    if ty == "std::option::Option<" + value + ">":
        return [*proof, *step]


def failure(b, n, m, case):
    drawn = legs(b, m)
    if not drawn:
        return
    yes, no, outer, terms = drawn
    if not into_else(b, n, yes, no):
        return
    before = list(outcomes(b, case[2]))
    steps = []
    for lane in outer:
        leg = b.d.legs[b.owner, lane]
        if not before or leg[-1] not in ("if", "else"):
            return
        selected = before.pop(0)
        proof = qualified(b, n, selected)
        if (selected[:2] != ("bool", leg[-1] == "if") or not proof
                or tuple(b.site(proof[1])["span"]) != leg[8:10]):
            return
        steps.extend(proof)
    if len(before) > 1 or any(c[:2] != ("variant", "Some") for c in before):
        return
    for c, operand in zip([*before, case], terms):
        proof = option(b, n, c, operand)
        if not proof:
            return
        steps.extend(proof)
    if terms[1][2] > terms[0][3]:
        # An actual switch on the next operand, visible only on Some.
        h = only(r for r in b.kind["Move"] if b.events[r]["op"] == "SwitchInt"
                 and tuple(b.site(r)["span"]) == terms[1][:2] and not b.site(r)["macros"])
        if (before or m.line != terms[1][2] or h is None or b.events[h]["type"] != "bool"
                or not any(c[:3] == ("variant", "Some", case[2]) for c in outcomes(b, b.events[h]["at"][0]))):
            return
        k = b.events[h]["at"][0]
        bb = b.blocks[k]
        w = only(b.defs[b.events[h]["place"]["local"]])
        if (not bb["real"] or bb["cleanup"] or bb["targets"] != bb["checked_targets"]
                or len(bb["targets"]) != 2 or w is None or b.events[w]["k"] != "CallResult"
                or not (c := call(b, w)) or not c.written or c.result != w or c.written[:2] != terms[1][:2]
                or c.target() not in c.names() or c.block.get("call_source") != "Normal"):
            return
        for z, offset in bb["targets"]:
            outcome = decision(b, k, z)
            if offset or not outcome or outcome[0][0] != "bool" or outcome[1] != [h, w]:
                return
        steps.extend([w, h])
    elif not no or m.line != no[2]:
        return
    return len(before), steps


def packed_ref(b, store, use):
    """One named address, its temporary, and its precise constructor slot."""
    a = b.definition(use)
    arg = b.events[use]
    if (a is None or arg["k"] != "Move" or arg["op"] != "Aggregate"
            or (i := issued(b, a)) is None or b.site(a) != b.site(i)
            or member(b, store, use) != tuple(b.site(i)["span"])):
        return
    q = b.events[i]
    p = q["place"]
    x, y = b.site(i)["span"]
    l = p["local"]
    if (p["projection"] or q["kind"] not in ("Shared", "Mut { kind: Default }")
            or q["store"] != arg["place"] or b.site(i)["macros"] or b.site(i)["callsite"] != [x, y]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, y))
            or not resolved_use(b, l, [x, y], False)):
        return
    ty = ("&" if q["kind"] == "Shared" else "&mut ") + b.v[l]["ty"]
    if (ty == b.v[arg["place"]["local"]]["ty"] == erased(b.events[a]["type"]) == erased(arg["type"])
            and arg["copy_type"] == (q["kind"] == "Shared")):
        return i, a, ty


def inner(b, i, outer):
    """An outstanding address was packed into the tested Option earlier."""
    q = b.events[outer]
    l = q["place"]["local"]
    w = only(k for k in b.defs[l] if b.events[k]["place"] == q["place"] and b.reaches(k, outer))
    if w is None:
        return
    agg = b.events[w].get("aggregate")
    if (not agg or agg["kind"] != "enum" or agg["adt"] != "Option" or agg["variant"] != 1
            or agg["name"] != "Some" or agg["arity"] != 1 or agg["constants"]):
        return
    args = inputs(b, w)
    if not args or set(args) != {0} or not (ref := packed_ref(b, w, args[0])) or ref[0] != i:
        return
    if b.v[l]["ty"] != "std::option::Option<" + ref[2] + ">":
        return
    label = only({s for t, s in anchors(b, l) if t.m.role == "dot" and binding(b, t.m.binding, l)})
    if label:
        return " for the Some payload of " + label, [w, args[0]]


def tuple_test(b, disc, part, fails, arm, pat):
    """Both reads come from the same tuple but select different fields."""
    e = b.events[disc]
    k = e["at"][0]
    bb = b.blocks[k]
    if (not bb["real"] or bb["cleanup"] or not bb.get("switch") or len(bb["targets"]) != 2
            or bb["targets"] != bb["checked_targets"] or [fails, 0] not in bb["targets"]
            or not (pos := only(z for z, offset in bb["targets"] if z != fails and not offset))
            or e["input"]["projection"] != [{"field": part}, "deref"]
            or [(v["index"], v["name"], v["tag"], v["arity"]) for v in e["variants"]]
            != [(0, "None", "0", 0), (1, "Some", "1", 1)]):
        return
    yes = decision(b, k, pos)
    no = decision(b, k, fails)
    if (not yes or not no or yes[1] != no[1] or no[1][1] != disc or no[0][:2] != ("variant", "None")
            or yes[0][:2] != ("variant", "Some") or b.events[yes[1][0]]["k"] != "Move"
            or b.site(yes[1][0]) != arm or b.site(disc)["macros"] or b.site(disc)["lowering"]
            or b.site(disc)["callsite"] != b.site(disc)["span"]):
        return
    payload = dict(e["input"], projection=[*e["input"]["projection"], {"downcast": 1}, {"field": 0}])
    u = only(a for a in b.kind["Borrow"] if b.events[a]["place"] == payload
             and pat[0] <= b.site(a)["span"][0] < b.site(a)["span"][1] <= pat[1]
             and yes[0] in outcomes(b, b.events[a]["at"][0]))
    if u is None:
        return
    q = b.events[u]
    slot = q["store"]["local"]
    a = only(b.peers(q["at"], "Assignment"))
    key = b.d.by_definition.get((b.body, *b.site(u)["span"]))
    decl = binding(b, key, slot)
    if (q["kind"] != "Mut { kind: Default }" or q["fields"] != [str(part), "0"] or a is None
            or not decl or decl[-1] != "mutref" or issued(b, a) != u or b.site(u) != b.site(a)
            or not b.v[slot].get("pattern") or tuple(b.v[slot]["pattern"]["span"]) != pat
            or q["store"]["projection"] or b.events[a]["place"] != q["store"]
            or b.v[slot]["ty"] != erased(b.events[a]["type"]) or not b.v[slot]["ty"].startswith("&mut ")):
        return
    ty = "&mut std::option::Option<" + b.v[slot]["ty"][5:] + ">"
    return yes[0], ty, [*yes[1], u, a], b.site(u)["span"]


def paired(b, t, n, i, gate, reason):
    """Two consecutive Option tests of a tuple, one fallback arm.

    Require both edge-specific readings in each style. In particular
    “matches None” cannot be reused as the receipt for Some then None.
    """
    m = t.m
    node, _, part = m.lane.partition(".")
    selected = b.d.legs.get((b.owner, node + ".0"))
    other = b.d.legs.get((b.owner, node + ".1"))
    site = b.site(n)
    if (part != "1" or not b.d.on_branch(m) or b.d.stroke_lanes.get(m.id) != m.lane
            or site["macros"] or site["span"] != site["callsite"] or site["lowering"]
            or not selected or not other or selected[4:8] != other[4:8] or other[4:8] not in b.d.hir["match"]
            or not selected[4] == site["span"][0] < site["span"][1] <= selected[8]
            or other[2] != m.line or other[10] != m.line or b.d.source[other[8]:other[9]] != b"_"
            or len([h for h in b.d.hir["leg"] if h[4] == b.owner and str(h[5]) == node]) != 2):
        return
    for pos, leg in enumerate((selected, other)):
        if (leg[-1] != "match" or leg[:4] not in b.d.hir["arm"]
                or not only(h for h in b.d.hir["leg"] if h[4] == b.owner and str(h[5]) == node
                            and h[6] == pos and h[:4] + h[7:] == leg)):
            return
    fails = gate[0][3]
    if b.sites[loc((fails, 0))]["callsite"] != list(other[:2]):
        return
    disc = gate[1][1]
    value = b.events[disc]["input"]
    l = value["local"]
    w = only(b.defs[l])
    if w is None or not b.scratch(l):
        return
    store = b.events[w]
    args = inputs(b, w) if store.get("aggregate") else None
    if (store["op"] != "Aggregate" or store["place"]["projection"]
            or store["aggregate"] != {"kind": "tuple", "arity": 2, "constants": []}
            or not args or set(args) != {0, 1} or b.site(w)["span"] != b.site(disc)["span"]
            or b.site(w)["span"][1] != site["span"][1]):
        return
    route = [w]
    types = []
    choices = []
    sources = []
    bindings = []
    for pos in range(2):
        ref = packed_ref(b, w, args[pos])
        p = dict(value, projection=[{"field": pos}, "deref"])
        d = only(a for a in b.kind["Assignment"] if b.events[a].get("input") == p
                 and b.events[a]["op"] == "Discriminant" and b.site(a) == b.site(disc))
        if (not ref or d is None or not b.reaches(w, d)
                or not (test := tuple_test(b, d, pos, fails, site, selected[8:10])) or ref[2] != test[1]):
            return
        choices.append(test[0])
        types.append(test[1])
        route.extend([ref[0], ref[1], args[pos], *test[2]])
        sources.append(ref[0])
        bindings.append(test[3])
    left, right = choices
    if (b.v[l]["ty"] != "(" + ", ".join(types) + ")" or left[3] != right[2]
            or outcomes(b, left[2]) or list(outcomes(b, right[2])) != [left]
            or b.pred.get((fails, 0)) != {tuple(b.blocks[c[2]]["end"]) for c in choices}
            or bindings[0][1] >= bindings[1][0]):
        return
    suffix = ""
    if i not in sources:
        slot = only(r for u in sources if (r := inner(b, i, u)))
        if not slot:
            return
        suffix, trail = slot
        route.extend(trail)
    matches = []
    for case, head, detail in zip(choices, ("When Rust matches None, ", "When matching Some then None, "),
                                  (suffix, ""), strict=True):
        end = only(j for j in b.peers(b.blocks[case[2]]["end"], "LoanEnd", b.events[i]["place"])
                   if b.events[j]["successor"] == [fails, 0])
        if end is None or not continuous(b, i, end):
            return
        stem = quote("the " + reason + detail + " ends")
        hit = t.match(stem + " here[.]", stem + "[.]", context=lambda m, seq, k, w: seq[k][0] == head)
        if not hit or not unique(t, hit):
            return
        matches.append((end, hit))
    if any(matches[0][1][s][0] >= matches[1][1][s][0] for s in (1, 2)):
        return
    for index, hit in matches:
        if index == n:
            yield hit, route, "loan ends on an ordered Option test of the tuple scrutinee"


def witness(b, n, i, a, gate):
    e = b.events[n]
    q = b.events[i]
    if (q["kind"] not in ("Shared", "Mut { kind: Default }") or q["place"]["projection"]
            or b.events[a]["auto_ref"] or not b.blocks[q["at"][0]]["real"] or q["store"]["projection"] or (suffix := holder(b, i, a)) is None
            or suffix not in names(b, i, n) or "" not in names(b, i, n)):
        return
    kind = "immutable" if q["kind"] == "Shared" else "mutable"
    for t in b.participants[e["place"]["local"]]:
        m = t.m
        if (not m.lane or m.role != "dot" or m.endpoints != (m.handle, None)
                or m.line != m.end or m.line <= written_row(b, n) or not (label := denotation(b, i, m))
                or not explicit(b, i, m)):
            continue
        # Another unqualified end on this same hover can imply a
        # second release on the selected failure. Require a clear
        # distinction even when one of the two clauses is explicit.
        if any(head == "On this path, " for seq in t.words for head, _ in seq):
            continue
        reason = kind + " borrow of " + label
        leg = b.d.legs.get((b.owner, m.lane.split("/")[-1]))
        if leg and leg[-1] == "match":
            yield from paired(b, t, n, i, gate, reason)
            continue
        cut = failure(b, n, m, gate[0])
        if not cut:
            continue
        position, via = cut
        head = "When matching Some then None, " if position else "When Rust matches None, "
        text = quote("the " + reason + suffix + " ends")
        hit = t.match(text + " here[.]", text + "[.]", context=lambda m, seq, k, w: seq[k][0] == head)
        if hit and unique(t, hit):
            yield hit, via, "loan ends on the failed pattern of a let chain"
        # For a bare two-way caption require the named loan from before
        # the condition. A scratch address in the test can coincide with
        # another, earlier loan of the same place.
        if position or not suffix or not (later := dual(b, i, n, *gate)):
            continue
        tail, after = later
        leg = b.d.legs[b.owner, m.lane.split("/")[-1].split(".")[0] + ".0"]
        x, y = b.site(after[0])["span"]
        if (b.site(i)["span"][1] > leg[4] or not leg[8] <= x < y <= leg[9] or b.site(after[0])["macros"]
                or not continuous(b, i, after[0]) or not any(c[:3] == ("variant", "Some", gate[0][2])
                    for c in outcomes(b, b.events[after[0]]["at"][0]))):
            continue
        phrase = quote("The " + reason + " ends" + tail)
        hit = t.match(phrase, phrase, context=lambda m, seq, k, w: not seq[k][0])
        if hit and unique(t, hit):
            yield hit, [*via, *after], "loan ends on None and continues to a later test of this let chain"


def run(b):
    if not (b.d.hir["test"] or b.d.hir["match"]):
        return
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or not switch(b, n)
                or e["successor"][1] or not b.root(e["place"]["local"])
                or not (gate := decision(b, e["at"][0], e["successor"][0]))
                or gate[0][:2] != ("variant", "None") or b.site(gate[1][0]) != b.site(n)):
            continue
        i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
        if i is None or not (src := origin(b, i, n)) or not continuous(b, i, n):
            continue
        if result := only(witness(b, n, i, src[1], gate)):
            hit, via, reason = result
            b.record([n], [hit], reason, via=list(dict.fromkeys([*src, *via])),
                     rows={b.by_target[hit[0]].m.line: "failure leg of the tested HIR conjunction"})
