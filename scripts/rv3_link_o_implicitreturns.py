"""Loan ends on normal returns of calls inserted for string patterns and write!.

Rustc supplies the comparison result to the match switch and the
activated formatter receiver to write_fmt. Recover that exact call
before using a caption that refers to eq or to "the call".
"""
from rv3_borrows import erased, issued, issue_store, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import on_site
from rv3_inventory import loc, region_points
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference
from rv3_link_o_latches import selection
from rv3_link_o_messages import delivery
from rv3_link_o_testends import denotation
from rv3_link_o_testlanes import holder
from rv3_link_phases import reservation
from rv3_link_possible import origin
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, joint, outcomes, written_row


EQ = "std::cmp::PartialEq::eq"
WRITERS = {"std::fmt::Write::write_fmt", "std::fmt::Formatter::<'a>::write_fmt"}


def compare(b, c):
    """The str operand has a specific source. Its bool result drives this arm."""
    site = c.site
    result = b.events[c.result]
    if (c.block["callee"] != EQ or c.block.get("call_source") != "MatchCmp" or not c.block.get("method")
            or c.written or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or result["type"] != "bool" or result["arity"] != 2 or set(c.args) != {1}):
        return
    read = c.args[1]
    op = b.events[read]
    d = b.definition(read)
    if (op["k"] != "Copy" or not op["copy_type"] or op["place"]["projection"] or erased(op["type"]) != "&str"
            or d is None or (u := issued(b, d)) is None or b.site(u) != site):
        return
    arg = b.events[u]
    p = arg["place"]
    j = only(b.defs[p["local"]])
    if (arg["kind"] != "Shared" or p["projection"] != ["deref"]
            or arg["store"] != op["place"] or not b.scratch(p["local"])
            or j is None or not b.reaches(j, u) or erased(b.events[j]["type"]) != "&str"
            or not (src := call(b, j)) or src.result != j or not src.written or src.written[-1] != "method"
            or src.target() != "as_str" or src.block.get("callee") != "std::string::String::as_str"
            or set(src.args) != {1}):
        return
    k, index = result["successor"]
    bb = b.blocks[k]
    if (index or not bb["checked"] or bb["tested"] != result["place"] or bb["targets"] != bb["checked_targets"]
            or len(bb["switch"]) != 1 or bb["switch"][0][0] != "0" or bb["invalid"]
            or bb["switch"][0][1] == bb["otherwise"]):
        return
    pick = decision(b, k, bb["otherwise"])
    skip = decision(b, k, bb["switch"][0][1])
    if (not pick or not skip or pick[0][:2] != ("bool", True) or skip[0][:2] != ("bool", False)
            or pick[1] != skip[1] or pick[1][-1] != c.result):
        return
    return src, [j, u, d, read, c.result, pick[1][0]]


def receiver(b, a, src):
    """Follow as_str's receiver back through at most two shared reborrows."""
    sent = src.args[1]
    w = b.events[sent]
    prev = b.definition(sent)
    if (w["k"] != "Move" or w["place"]["projection"] or not w["move_out"]
            or prev is None or not b.events[prev].get("auto_ref")):
        return
    via = [sent]
    for _ in range(2):
        if prev == a:
            return via
        # The match may read the shared result of a call made with a
        # fresh mutable reborrow. This proves the argument, not a
        # guarantee about the callee's choice of return value.
        if b.events[prev]["k"] == "CallResult":
            c = call(b, prev)
            if (not c or c.result != prev or set(c.args) != {1} or not c.written
                    or c.target() not in c.names() or erased(b.events[prev]["type"]) != "&std::string::String"):
                return
            arg = b.definition(c.args[1])
            if arg is None:
                return
            u = only(b.peers(b.events[arg]["at"], "Reservation"))
            phase = u is not None and reservation(b, u)
            if (phase and phase.invoke.result == prev and b.events[u]["place"] ==
                    dict(local=b.events[a]["place"]["local"], projection=["deref"]) and b.reaches(a, u)):
                return [*via, prev, *phase.cuts()]
            return
        i = issued(b, prev)
        if i is None:
            return
        q = b.events[i]
        l = q["place"]["local"]
        if q["kind"] != "Shared" or q["place"]["projection"] != ["deref"] or not b.v[l]["ref"]:
            return
        via.extend([i, prev])
        prev = only(w for w in b.defs[l] if b.reaches(w, i))
        if prev is None:
            return
    if prev == a:
        return via


def pattern(b, n, a, c):
    if not (data := compare(b, c)):
        return
    src, via = data
    if not (sent := receiver(b, a, src)):
        return
    x, y = c.site["span"]
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match"
               and h[11] <= x < y <= h[12] and h[7] <= src.written[0] < src.written[1] < h[11])
    if (not leg or leg[7:11] not in b.d.hir["match"] or leg[:4] not in b.d.hir["arm"]
            or leg[13] != written_row(b, n)):
        return
    cases = outcomes(b, b.events[n]["at"][0])
    steps = [*sent, *via]
    if not cases:
        if (x, y) == leg[11:13]:
            return "", steps
        return
    # In a two-literal or-pattern, the second eq can be reached only
    # from the first failed comparison of the same as_str result.
    if len(cases) > 2 or cases[-1][:2] != ("bool", False) or cases[-1][3] != b.events[n]["at"][0]:
        return
    for case in cases:
        probe = decision(b, *case[2:4])
        if not probe or probe[0] != case or not selection(b, case):
            return
        steps.extend(probe[1])
    j = probe[1][-1]
    first = call(b, j)
    if not first or first.result != j or not (prior := compare(b, first)) or prior[0].result != src.result:
        return
    start, stop = first.site["span"]
    if ((start, y) != leg[11:13] or not stop < x or b.d.source[stop:x].strip() != b"|"
            or b.events[j]["successor"] != [cases[-1][2], 0]):
        return
    return "the comparison is false", [*steps, *prior[1]]


def writer(b, i, a, n, c):
    q = b.events[i]
    mac = macro_call(b, n)
    if (not mac or mac[1] not in ("write", "writeln") or macro_call(b, c.result) != mac
            or not c.block.get("method") or c.block.get("call_source") != "Normal" or c.written
            or set(c.args) != {1, 2} or outcomes(b, b.events[n]["at"][0])
            or b.events[c.result]["type"] != "std::result::Result<(), std::fmt::Error>"):
        return
    first, second = c.block["arguments"]
    if (not second["macros"] or second["macros"][-1] != list(mac[:2]) or second["callsite"] != list(mac[2])
            or second["macros"][0][1] != ("$crate::format_args_nl" if mac[1] == "writeln" else "$crate::format_args")
            or not mac[2][0] <= first["span"][0] < first["span"][1] <= mac[2][1]):
        return
    send = c.args[2]
    arg = b.definition(send)
    if (arg is None or not (fmt := call(b, arg)) or fmt.result != arg
            or fmt.block["callee"] != "std::fmt::Arguments::<'a>::new"
            or macro_call(b, arg) != mac or b.events[send]["k"] != "Move"):
        return
    if q["k"] == "Reservation":
        use = c.args[1]
        w = b.events[use]
        active = only(z for z in b.kind["Activation"] if b.events[z]["loan"] == q["loan"])
        at = b.events[n]["at"]
        if (q["kind"] != "Mut { kind: TwoPhaseBorrow }" or reference(b, i) != a or not b.events[a]["auto_ref"]
                or b.site(i) != first or b.site(a) != first or w["k"] != "Move" or w["copy_type"]
                or not w["move_out"] or w["place"] != q["store"] or b.definition(use) != a
                or only(b.users[q["store"]["local"]]) != use or active is None
                or b.events[active]["at"] != at or b.events[active]["place"] != q["place"]
                or b.raw["loans"][q["loan"]].get("activate") != at or macro_call(b, active) != mac
                or tuple(at) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
            return
        return "", [i, a, active, use, arg, send, c.result]
    # A named reference may itself be borrowed to supply a format argument.
    if q["kind"] == "Shared" and (via := origin(b, i, n)):
        part = only((j, route) for j in b.users[q["store"]["local"]] if b.events[j]["k"] == "Borrow"
                    and b.events[j]["place"] == q["store"] and b.reaches(a, j)
                    and macro_call(b, j) == mac and (route := delivery(b, j, mac)))
        if part and part[1][2] is not None and c.result in part[1][1] and arg in part[1][1]:
            return "", [*via, part[0], *part[1][1], part[1][2]]


def fork(b, n, m, case):
    """At a nested split the dot shares an endpoint with a child connector."""
    outer = b.d.leg(m)
    test = b.sites[loc(b.blocks[case[2]]["end"])]
    if (not m.lane or "/" in m.lane or not m.lane.endswith(".0") or not outer or outer[-1] != "if"
            or case[:2] != ("bool", True) or outer[8:10] != tuple(test["span"])
            or m.id in b.d.stroke_lanes and b.d.stroke_lanes[m.id] != m.lane):
        return
    center = only((float(dot.get("cx")), float(dot.get("cy")))
                  for node in b.d.panel.iter() if node.get("data-rv-id") == m.id
                  for dot in node.iter() if dot.get("cx") and dot.get("cy"))
    if not center:
        return
    x, y = b.site(n)["span"]
    enters, leaves = False, False
    for mark, el in b.d.strokes:
        if mark.handle != m.handle or mark.role != "branch_line":
            continue
        if mark.lane == m.lane and mark.end == m.line and el.get("points"):
            pts = [tuple(map(float, z.split(","))) for z in el.get("points").split()]
            if len(pts) == 4:
                a, u, v, d = pts
                foot = ((u[0] + v[0])/2, u[1])
                if a[0] == u[0] and d[0] == v[0] and a[1] < u[1] == v[1] and foot == center:
                    enters = True
        if mark.lane.startswith(m.lane + "/") and mark.line == m.line and el.get("x2"):
            leg = b.d.legs.get((b.owner, mark.lane.split("/")[-1]))
            if (leg and leg[-1] == "match" and leg[8] <= x < y <= leg[9]
                    and outer[0] <= leg[4] < leg[5] <= outer[1]
                    and (float(el.get("x1")), float(el.get("y1"))) == center
                    and float(el.get("y2")) > center[1]):
                leaves = True
    return enters and leaves


def candidates(b, i, n, suffix, condition, eq):
    q = b.events[i]
    kind = "immutable" if q["kind"] == "Shared" else "mutable"
    for t in b.participants[q["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or not m.hit or m.line != m.end or m.line != written_row(b, n)
                or m.endpoints != (m.handle, None)
                or not b.d.on_branch(m) or not on_site(b, n, m) or not (src := denotation(b, i, m))):
            continue
        stem = "[Tt]he " + quote(kind + " borrow of " + src + suffix + " ends")
        long, short = (" when eq returns.", " on return from eq.") if eq else (" when the call returns.", " on return.")
        hit = t.match(stem + quote(long), stem + quote(short))
        if not hit or not unique(t, hit):
            continue
        label = t.words[0][hit[1][0]][0]
        if not check_path(b, n, m, label):
            continue
        if condition:
            cases = outcomes(b, b.events[n]["at"][0])
            if not label.startswith("When ") or not label.endswith(condition + ", "):
                continue
            terms = label[5:-2].split(" and ")
            if len(terms) != len(cases) or not joint(b, cases, terms):
                continue
            if len(cases) == 2 and cases[0][0] == "bool":
                if not fork(b, n, m, cases[0]):
                    continue
            elif m.lane or b.d.stroke_lanes.get(m.id):
                continue
        elif label or m.lane or b.d.stroke_lanes.get(m.id):
            continue
        yield hit


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.reasons[n] or b.rows[n]["rule"] or e["loan"] is None or not b.root(e["place"]["local"])
                or e["imaginary"]):
            continue
        bb = b.blocks[e["at"][0]]
        eq = bb.get("callee") == EQ
        if (not eq and bb.get("callee") not in WRITERS or bb["end"] != e["at"] or not bb["real"]
                or bb["cleanup"] or not bb["checked"] or bb["checked_targets"] != bb["targets"]
                or edges(b, e["at"]) != [tuple(e["successor"])] or not (c := call(b, n))
                or b.events[c.result]["successor"] != e["successor"] or b.site(c.result) != b.site(n)):
            continue
        i = only(u for kind in LEND for u in b.kind[kind] if b.events[u]["loan"] == e["loan"])
        if i is None or not continuous(b, i, n) or (a := issue_store(b, i)) is None:
            continue
        suffix = holder(b, i, a)
        if suffix is None or suffix not in names(b, i, n):
            continue
        if eq:
            via = origin(b, i, n)
            if not via or not (proof := pattern(b, n, a, c)):
                continue
            why = "end on return from a string pattern comparison"
        else:
            via = []
            if not (proof := writer(b, i, a, n, c)):
                continue
            why = "end on return from a formatting write"
        condition, steps = proof
        hit = only(candidates(b, i, n, suffix, condition, eq))
        if hit:
            b.record([n], [hit], why, via=list(dict.fromkeys([*via, *steps])))
