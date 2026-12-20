"""Loan ends at the entry of a selected match arm or the else of if let.

A switch may be rows away from the place where the chosen arm starts.
Require the actual operand, a complete mapping from patterns to targets,
one incoming edge there and an exact occurrence on the corresponding
physical stroke. The heading must single out that same edge.
"""
import re

from rv3_contact import resolved_use
from rv3_end_origins import at_edge, switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_o_fallthrough import fixed_receiver, location, source, test
from rv3_link_o_options import fixed_input
from rv3_link_o_testends import denotation
from rv3_link_o_testlanes import discriminated, holder
from rv3_link_phases import reservation
from rv3_link_possible import distinct, origin
from rv3_observe import LEND, READS, only, quote
from rv3_paths import cycle, outcomes, written_row


def arms(b, n, m, leg):
    """All and only the unguarded arms of this HIR match, in order."""
    if (leg[-1] != "match" or leg[4:8] not in b.d.hir["match"] or leg[2] != m.line
            or b.site(n)["span"][0] != leg[4] or leg[6] != written_row(b, n)):
        return
    node = m.lane.split(".")[0]
    group = sorted(h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:11] == leg[4:8])
    if (len(group) < 2 or any(g[4] == b.owner and str(g[5]) == node for g in b.d.hir["guard"])):
        return
    prev = b.site(n)["span"][1]
    for index, h in enumerate(group):
        a = h[:4] + h[7:]
        if (str(h[5]) != node or h[6] != index or h[-1] != "match" or h[:4] not in b.d.hir["arm"]
                or a != b.d.legs.get((b.owner, node + "." + str(index)))
                or not prev < a[8] < a[9] < a[0] < a[1] < leg[5]):
            return
        prev = a[1]
    return [b.d.source[h[11]:h[12]].decode() for h in group]


def integer(b, n, m, leg, labels, read, prefix):
    """Prove the tested integer and a final wildcard, without evaluating it."""
    e = b.events[n]
    bb = b.blocks[e["at"][0]]
    op = b.events[read]
    p = op["place"]
    l = p["local"]
    a, z = b.site(n)["span"]
    token = only(h for h in b.d.hir["use"] if h[4] == b.owner and a < h[0] < h[1] == z)
    limit = {"u8": 255, "i32": 2**31 - 1}
    if (not token or b.d.source[a:token[0]].strip() != b"match" or not resolved_use(b, l, list(token[:2]), True)
            or op["k"] != "Copy" or op["type"] != b.v[l]["ty"] or op["type"] not in limit
            or p["projection"] or bb["invalid"] or labels[-1] != "_"
            or len(set(labels)) != len(labels) or any(not re.fullmatch("0|[1-9][0-9]{0,9}", x)
                                                       or int(x) > limit[op["type"]] for x in labels[:-1])
            or [x[0] for x in bb["switch"]] != labels[:-1]):
        return
    via = [read]
    if b.v[l]["arg"]:
        if b.defs[l]:
            return
    else:
        # A literal stored into a local still has all checked targets.
        j = only(b.defs[l])
        if j is None or not b.reaches(j, read):
            return
        value = b.events[j]
        site = b.site(j)
        if (value["k"] != "Assignment" or value["op"] != "Use" or not value["constant"]
                or value["type"] != op["type"] or value["place"] != p or value["input"] or value["fields"]
                or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
                or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == tuple(site["span"]))
                or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == tuple(site["span"])
                            and h[10:12] == tuple(b.v[l]["source"]["span"]))):
            return
        via.append(j)
    destinations = [z for _, z in bb["switch"]] + [bb["otherwise"]]
    if (bb["targets"] != [[z, 0] for z in destinations]
            or any(not b.blocks[z]["real"] or b.blocks[z]["cleanup"] for z in destinations)):
        return
    tag = labels[destinations.index(e["successor"][0])]
    end = b.sites[loc(e["successor"])]
    x, y = end["callsite"]
    if (tag != b.d.source[leg[8]:leg[9]].decode()
            or tag != "_" and (x, y) != leg[8:10]
            or tag == "_" and not leg[0] <= x < y <= leg[1]
            or end["macros"] or end["lowering"] or end["span"] != end["callsite"]):
        return
    if (prefix == f"In the {tag} arm, "
            or len(labels) == 2 and tag == "_" and prefix == f"For values other than {labels[0]}, "):
        return "integer match arm", via


def option(b, i, j):
    """A checked Option value, its address, or a converting method."""
    steps = discriminated(b, j)
    p = b.events[j]["input"]
    if steps is None or source(b, j) != steps or not b.v[p["local"]]["ty"].startswith(
            ("std::option::Option<", "&std::option::Option<", "&mut std::option::Option<")):
        return
    if not steps:
        l = p["local"]
        if fixed := fixed_input(b, j, p):
            return fixed[1]
    else:
        q = b.events[i]
        l = q["place"]["local"]
        if len(steps) == 2:
            if steps[0] != i or q["store"]["local"] != p["local"] or q["place"]["projection"]:
                return
            fixed = fixed_input(b, j, p)
            if fixed:
                return [*steps, *fixed[1]]
        else:
            phases = reservation(b, i) if q["k"] == "Reservation" else None
            if (not phases or not phases.method() or phases.invoke.result != steps[0]
                    or phases.invoke.args != {1: phases.move}
                    or b.events[phases.activate]["place"] != q["place"]
                    or b.events[steps[0]]["callee"] not in {
                        "std::option::Option::<T>::as_mut", "std::option::Option::<T>::as_deref_mut"}):
                return
            if via := fixed_receiver(b, j, p):
                if via[:4] == [steps[0], phases.move, phases.store, i]:
                    return via
                return
    if b.v[l]["arg"] and not b.defs[l]:
        return steps


def none(b, i, n, m, leg, labels, read, prefix):
    e = b.events[n]
    k, z = e["at"][0], e["successor"][0]
    bb = b.blocks[k]
    gate = decision(b, k, z)
    if not gate or gate[0][:2] != ("variant", "None") or gate[1][0] != read:
        return
    j = gate[1][1]
    w = b.events[j]
    if (w["k"] != "Assignment" or w["place"] != bb["tested"] or w["type"] != "isize"
            or b.site(j)["lowering"] or b.site(j)["macros"] or b.site(j)["span"] != b.site(j)["callsite"]
            or (steps := option(b, i, j)) is None):
        return
    via = [read, j, *steps]
    target = b.sites[loc(e["successor"])]
    x, y = target["span"]
    if target["macros"] or target["lowering"] or target["span"] != target["callsite"]:
        return
    if labels:
        other = bb["otherwise"]
        if (len(bb["switch"]) != 2 or bb["invalid"] != [other] or b.blocks[other]["targets"]
                or len(labels) != 2 or not re.fullmatch(r"Some\(\w+\)", labels[0])
                or labels[1] != "None" or not m.lane.endswith(".1") or prefix != "In the None arm, "
                or not leg[0] <= x < y <= leg[1] or tuple(b.site(n)["span"]) != (leg[4], b.site(j)["span"][1])
                or b.d.source[leg[4]:b.site(j)["span"][0]].strip() != b"match"):
            return
        yes = bb["switch"][1][1]
        if (bb["switch"] == [["0", z], ["1", yes]] and bb["targets"] == [[z, 0], [yes, 0], [other, 0]]
                and decision(b, k, yes) == (("variant", "Some", k, yes, j), [read, j])):
            return "None match arm", via
        return
    if (bb["invalid"] or bb["otherwise"] != z or prefix != "When Rust matches None, "
            or not m.lane.endswith(".1") or not test(b, n)):
        return
    yes = b.d.legs.get((b.owner, m.lane[:-1] + "0"))
    if (not yes or yes[-1] != "if" or yes[4:8] not in b.d.hir["if"]
            or not re.fullmatch(rb"Some\(\w+\)", b.d.source[slice(*b.site(n)["span"])])
            or not only(h for h in b.d.hir["test"] if h[4] == b.owner and h[:2] == yes[8:10]
                        and h[6:8] == tuple(b.site(n)["span"]) and h[10:12] == tuple(b.site(j)["span"]))):
        return
    if leg:
        if (leg[-1] == "else" and leg[4:12] == yes[4:12] and m.line == leg[2] == yes[3] == target["line"]
                and (x, y) == (yes[1] - 1, yes[1]) and b.d.source[x:y] == b"}"
                and target.get("ends_slot") == w["input"]["local"]):
            return "else entry on None", via
    # Direct Ref loans at an implicit else already belong to the
    # fallthrough proof. This rule adds the activated method case.
    elif (b.events[i]["k"] == "Reservation" and location(b, n, "None", j, m)
          and target.get("ends_slot") == w["input"]["local"]):
        return "implicit else entry on None", via


def entry(b, i, n, m, read, prefix):
    leg = b.d.legs.get((b.owner, m.lane))
    if leg and leg[-1] == "match":
        labels = arms(b, n, m, leg)
        if not labels:
            return
        if labels[-1] == "_":
            return integer(b, n, m, leg, labels, read, prefix)
    else:
        labels = None
    return none(b, i, n, m, leg, labels, read, prefix)


def matches(b, i, n, suffix, read):
    kind = "immutable" if b.events[i]["kind"] == "Shared" else "mutable"
    for t in b.participants[b.events[n]["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or not m.lane or "/" in m.lane or m.line != m.end or m.line == written_row(b, n)
                or m.endpoints != (m.handle, None) or b.d.stroke_lanes.get(m.id) != m.lane
                or not (label := denotation(b, i, m))):
            continue
        stem = "[Tt]he " + quote(kind + " borrow of " + label + suffix + " ends")
        hit = t.match(stem + " here[.]", stem + "[.]", context=at_edge(b, n))
        if hit and unique(t, hit):
            prefix = t.words[0][hit[1][0]][0]
            pos = entry(b, i, n, m, read, prefix)
            if pos and distinct(b, i, n, m, prefix, suffix):
                yield hit, m.line, *pos


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.reasons[n] or b.rows[n]["rule"] or e["loan"] is None or e.get("imaginary") is not False
                or not switch(b, n) or not b.root(e["place"]["local"]) or b.site(n)["macros"]
                or b.site(n)["lowering"] or b.site(n)["span"] != b.site(n)["callsite"]):
            continue
        k, z = e["at"][0], e["successor"][0]
        bb = b.blocks[k]
        targets = bb["targets"]
        if (bb["end"] != e["at"] or not bb["checked"] or not bb["real"] or bb["cleanup"]
                or targets != bb["checked_targets"] or e["successor"] not in targets or e["successor"][1]
                or len({to for to, _ in targets}) != len(targets) or b.pred.get((z, 0)) != {tuple(e["at"])}
                or any(not 0 <= to < len(b.blocks) or pos for to, pos in targets)
                or not b.blocks[z]["real"] or b.blocks[z]["cleanup"] or cycle(b, k) or outcomes(b, k)):
            continue
        read = only(b.peers(e["at"], READS))
        if read is None:
            continue
        r = b.events[read]
        if (r["op"] != "SwitchInt" or r["place"] != bb["tested"] or not r["copy_type"]
                or r["ordinal"] or b.site(read) != b.site(n)):
            continue
        i = only(j for knd in LEND for j in b.kind[knd] if b.events[j]["loan"] == e["loan"])
        if (i is None or not (via := origin(b, i, n)) or not continuous(b, i, n)
                or (suffix := holder(b, i, via[1])) is None or suffix not in names(b, i, n)):
            continue
        picked = only(matches(b, i, n, suffix, read))
        if picked:
            hit, line, pos, steps = picked
            b.record([n], [hit], "loan ends at " + pos, via=list(dict.fromkeys([*via, *steps])), rows={line: pos})
