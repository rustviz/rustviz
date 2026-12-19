"""Conditional destruction at a joined reassignment.

There are two different decisions. The written if fills the slot
moved into the assignment. A separate post-elaboration test decides
whether its previous occupant still needs dropping. Read the join
only with evidence for both, on the store side of the incoming arm.
"""
import re

from rv3_contact import column
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_o_boxonly import contrary
from rv3_link_o_normal import retained
from rv3_link_o_projections import binding
from rv3_link_o_rhsdrops import closing
from rv3_observe import only, quote
from rv3_overwrites import attached, same_place
from rv3_paths import outcomes
from rv3_writes import written


def mixed(b, e):
    """Check the incoming edges, including a mix inside one arm."""
    end = e["at"][0]
    expect = {k for k, _ in b.pred[end, 0]}
    found = set()
    states = set()
    for a in e["arrivals"]:
        path = a["via"]
        if (a["parts"] or len(path) < 2 or path[-1] != end or len(path) != len(set(path))
                or a["root"] != a["any"] or not (a["root"] or a["absent"])
                or a["whole"] != (a["root"] and not a["absent"])):
            return False
        for k, j in zip(path, path[1:]):
            bb = b.blocks[k]
            if (not bb["real"] or bb["cleanup"] or [j, 0] not in bb["targets"]
                    or bb["checked_targets"] != bb["targets"]):
                return False
        if len(path) == 2:
            found.add(path[0])
        if a["root"] != a["absent"]:
            states.add(a["whole"])
    return len(found) == 2 and found == expect and states == {False, True}


def guarded(b, i, w):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    bb = b.blocks[e["at"][0]]
    if (p["projection"] or not b.root(l) or not b.v[l]["needs_drop"]
            or not e["replace"] or not e["tracked"] or not e["glue"] or not e["drop_live"]
            or not [p] == e["glue_paths"] == e["initialized"] == e["absent"]
            or not bb["real"] or bb["cleanup"] or bb["targets"] != bb["checked_targets"]
            or [q for q in bb["targets"] if not b.blocks[q[0]]["cleanup"]] != [e["normal"]]
            or not b.blocks[e["normal"][0]]["real"] or outcomes(b, e["at"][0]) or not mixed(b, e)):
        return
    origins = [int(k) for k in re.findall(r"'\?(\d+)", b.events[w]["type"])]
    # These are the regions in the type of the old slot. The NLL
    # point sets are indexed by borrow region, a different identity.
    if (origins != e["drop_origins"] or len(b.defs[l]) < 2
            or any(b.events[j]["type"] != b.events[w]["type"] for j in b.defs[l])):
        return
    graph = {g["bb"]: g for g in b.raw["runtime_graph"]}
    kept = retained(b, i, graph)
    if not kept or kept[0] != "flag":
        return
    n, = kept[1]
    r = b.events[n]
    g = r["guard"]
    node = graph[g["on"]]
    if (r["place"] != p or r["fields"] or node["flag"] or node["box"] or node["dispatch"]
            or r["runtime"] != [g["on"], 0] or len(graph[g["switch"]]["targets"]) != 2
            or any(k not in graph for k in node["targets"])
            or [k for k in node["targets"] if not graph[k]["cleanup"]] != [g["off"]]):
        return
    return n


def choices(b, cond, defs):
    """Resolve a Boolean test, or two consecutive tests sharing the else."""
    parts = [cond]
    tree = [h for h in b.d.hir["operation"] if h[4] == b.owner and h[:4] == cond]
    if tree:
        op = only(tree)
        if (not op or op[-1] != "binary" or op[6] != cond[0] or op[11] != cond[1]
                or b.d.source[op[7]:op[10]].strip() != b"&&"):
            return
        parts = [op[6:10], op[10:14]]
    yes, no, via = [], [], []
    for part in parts:
        k = only(k for k, bb in enumerate(b.blocks) if bb.get("tested")
                 and tuple(b.sites[loc(bb["end"])]["span"]) == part[:2])
        if k is None:
            return
        bb = b.blocks[k]
        if (not bb["real"] or bb["cleanup"] or len(bb["targets"]) != 2
                or bb["checked_targets"] != bb["targets"]):
            return
        arms = {}
        for dest, offset in bb["targets"]:
            proof = decision(b, k, dest)
            if (not proof or offset or proof[0][0] != "bool" or not b.blocks[dest]["real"]
                    or b.blocks[dest]["cleanup"]):
                return
            arms[proof[0][1]] = proof
        if set(arms) != {True, False} or arms[True][1] != arms[False][1]:
            return
        yes.append(arms[True][0])
        no.append(arms[False][0])
        via.extend(arms[True][1])
    if (len(yes) == 2 and (yes[0][3] != yes[1][2] or no[0][3] != no[1][3])
            or outcomes(b, b.events[defs[0]]["at"][0]) != yes
            or outcomes(b, b.events[defs[1]]["at"][0]) != (no if len(no) == 1 else [])):
        return
    return via


def fork(b, node, edit, defs):
    arms = []
    for k, role in enumerate(("if", "else")):
        leg = b.d.legs.get((b.owner, f"{node}.{k}"))
        if (not leg or leg[-1] != role or leg[4:8] != edit[10:14]
                or not only(h for h in b.d.hir["leg"] if h[4] == b.owner and str(h[5]) == node
                            and h[6] == k and h[:4] + h[7:] == leg)):
            return
        arms.append(leg)
    yes, no = arms
    if (yes[4:8] not in b.d.hir["if"] or yes[8:12] != no[8:12]
            or not yes[4] < yes[8] < yes[9] < yes[0] < yes[1] < no[0] < no[1] == yes[5]):
        return
    ordered = []
    for arm in arms:
        j = only(j for j in defs for a, z in [b.site(j)["span"]] if arm[0] <= a < z <= arm[1])
        if j is None or contrary(b, j):
            return
        e = b.events[j]
        if (e["k"] != "Assignment" or e["op"] not in ("Use", "Aggregate") or e["successor"]
                or b.site(j)["span"] != b.site(j)["callsite"] or not e["repr"]["glue"]
                or b.site(j)["macros"] or b.site(j)["lowering"]):
            return
        ordered.append(j)
    return choices(b, yes[8:12], ordered)


def receipts(b, i, w, edit, defs):
    l = b.events[i]["place"]["local"]
    row = edit[3]
    for t in b.participants[l]:
        m = t.m
        lane = b.d.stroke_lanes.get(m.id, "")
        node, _, side = lane.partition(".")
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.lane or not b.d.on_branch(m)
                or side not in ("0", "1") or m.line != row or m.end != row or not m.hit
                or not binding(b, m.binding, l) or not (label := column(b, l, m))
                or not label == attached(b, i, m) == attached(b, w, m)
                or edit[6:8] not in b.d.tokens[m.handle]
                or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]):
            continue
        if (not any(s.handle == m.handle and s.role == "branch_line" and s.lane == lane
                    and s.line < row == s.end for s, _ in b.d.strokes)
                or not any(s.handle == m.handle and s.role == "line" and not s.lane
                           and s.line == row < s.end for s, _ in b.d.strokes)
                or not (tests := fork(b, node, edit, defs))):
            continue
        if any(len(seq) != 3 or [head for head, _ in seq] != ["At the join, ", "", ""]
               for seq in t.words):
            continue
        ty = b.v[l]["ty"]
        if ty == "std::string::String":
            value = "owns a String."
        elif re.fullmatch(r"\w+(?:<'_>)?", ty):
            value = "holds a " + ty.split("<")[0] + "."
        else:
            continue
        if (t.words[0][-1][1] != label + " now " + value
                or t.words[1][-1][1] != label + " " + value):
            continue
        who = quote(label)
        hit = t.match(
            ["only some paths bring an initialized " + who + r" to this assignment\.",
             "Rust checks a drop flag and drops " + who + r" only if it still holds a value\."],
            [who + r" may be uninitialized before assignment\.", who + r" dropped if initialized\."])
        if hit and hit[1] == hit[2] == [0, 2]:
            yield hit, tests


def run(b):
    for i in b.kind["DropSite"]:
        e = b.events[i]
        if (b.rows[i]["rule"] or b.reasons[i] or not e["replace"] or e["place"] not in e["absent"]
                or e["place"]["projection"]):
            continue
        w = same_place(b, i)
        if (w is None or not (edit := written(b, w)) or not (data := closing(b, i, w, edit))
                or data[0] != "assignment" or len(data[2]) != 4):
            continue
        _, row, via = data
        n = guarded(b, i, w)
        if n is None:
            continue
        if result := only(receipts(b, i, w, edit, via[2:])):
            hit, tests = result
            b.record([i, n], [hit], "drop flag before a joined replacement",
                     via=[*via, *tests], rows={row: "HIR right side closes on the guarded store"})
