"""A loan can end on the real edge *after* a match has selected a pattern.

The extra target in the borrow checker's graph is the next pattern,
not another possible destination for this matched value.
"""
import re

from rv3_contact import resolved_use
from rv3_inventory import loc
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_o_armentry import arms
from rv3_link_o_latches import selection
from rv3_link_o_reused import from_entry
from rv3_link_o_testends import denotation
from rv3_link_o_testlanes import discriminated, holder
from rv3_link_possible import distinct, origin
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, cycle, outcomes, written_row


def integer(b, read, labels):
    """A resolved local, either an input or a single typed literal."""
    op = b.events[read]
    p = op["place"]
    l = p["local"]
    a, z = b.site(read)["span"]
    token = only(h for h in b.d.hir["use"] if h[4] == b.owner and a < h[0] < h[1] == z)
    if (not token or b.d.source[a:token[0]].strip() != b"match"
            or not resolved_use(b, l, list(token[:2]), True)
            or op["k"] != "Copy" or op["type"] != "i32" or op["type"] != b.v[l]["ty"]
            or labels[-1] != "_" or len(labels) != len(set(labels))
            or any(not re.fullmatch("0|[1-9][0-9]{0,9}", x) or int(x) >= 2**31 for x in labels[:-1])):
        return
    if b.v[l]["arg"]:
        if not b.defs[l]:
            return []
        return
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
    return [j]


def selection_order(b, read, case, labels, index, leg):
    """Recover the full dispatch table in source arm order, including the fallback."""
    kind, variant, k, to, j = case
    bb = b.blocks[k]
    dest = dict(bb["switch"])
    if (len(dest) != len(bb["switch"]) or bb["otherwise"] in dest.values()
            or len(set(dest.values())) != len(dest)
            or bb["targets"] != [[z, 0] for z in [*dest.values(), bb["otherwise"]]]):
        return
    if kind == "test":
        steps = integer(b, read, labels)
        if steps is None or bb["invalid"] or list(dest) != labels[:-1]:
            return
        order = [*dest.values(), bb["otherwise"]]
        tag = labels[index]
    elif kind == "variant":
        test = decision(b, k, to)
        if len(labels) == 2 and labels[0] == "None" and labels[1] != "Some(_)":
            # The unselected payload can have a real binding.
            match = re.fullmatch(r"Some\(([a-z][a-z_0-9]*)\)", labels[1])
            arm = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:11] == leg[4:8]
                       and h[6] == 1)
            if not match or not arm or not only(h for h in b.d.hir["definition"]
                    if h[4] == b.owner and h[:2] == (arm[11] + 5, arm[12] - 1) and h[-1] == match[1]):
                return
            labels = ["None", "Some(_)"]
        if (not test or test[0] != case or test[1] != [read, j]
                or set(labels) != {"None", "Some(_)"} or len(labels) != 2
                or list(dest) != ["0", "1"] or bb["invalid"] != [bb["otherwise"]]
                or b.events[j]["op"] != "Discriminant" or not b.events[j]["input"]
                or [(v["name"], v["tag"]) for v in b.events[j]["variants"]] != [("None", "0"), ("Some", "1")]):
            return
        span = b.site(j)["span"]
        x, y = b.site(read)["span"]
        trace = discriminated(b, j)
        if (trace is None or b.site(j)["macros"] or b.site(j)["lowering"]
                or b.site(j)["callsite"] != span or not x < span[0] < span[1] == y
                or b.d.source[x:span[0]].strip() != b"match"):
            return
        order = [dest["0" if label == "None" else "1"] for label in labels]
        tag = variant
        steps = [j, *trace]
    else:
        return
    if (order[index] == to and all(b.blocks[v]["real"] and not b.blocks[v]["cleanup"] for v in order)
            and index + 1 < len(order)):
        return tag, order[index + 1], steps


def matched(b, n, m):
    e = b.events[n]
    d, pos = e["at"]
    head = b.blocks[d]
    leg = b.d.legs.get((b.owner, m.lane))
    if (pos or head["end"] != e["at"] or not head["checked"] or not head["real"] or head["cleanup"]
            or not leg or leg[-1] != "match" or leg[8:10] != tuple(b.site(n)["span"])
            or leg[10] != m.line or cycle(b, d) or not from_entry(b, d)
            or e["successor"][1] or head["targets"] != [e["successor"]]
            or b.pred[tuple(e["successor"])] != {tuple(e["at"])}):
        return
    out = b.sites[loc(e["successor"])]
    x, y = out["span"]
    end = b.blocks[e["successor"][0]]
    if (not end["real"] or end["cleanup"] or end == head or not leg[0] <= x < y <= leg[1]
            or out["callsite"] != out["span"] or out["macros"] or out["lowering"]):
        return
    case = only(outcomes(b, d))
    if not case or case[3] != d or not selection(b, case):
        return
    bb = b.blocks[case[2]]
    r = only(b.peers(bb["end"], READS))
    if r is None:
        return
    op = b.events[r]
    site = b.site(r)
    if (op["op"] != "SwitchInt" or op["place"] != bb["tested"] or op["place"]["projection"]
            or op["ordinal"] or not op["copy_type"] or site["macros"] or site["lowering"]
            or site["span"] != site["callsite"] or not (labels := arms(b, r, m, leg))):
        return
    index = int(m.lane.split(".")[1])
    if index >= len(labels) or not (order := selection_order(b, r, case, labels, index, leg)):
        return
    tag, next_arm, proof = order
    if head["checked_targets"] == [e["successor"], [next_arm, 0]] and next_arm != e["successor"][0]:
        return "In the " + tag + " arm, ", [r, *proof]


def pair(b, n, j, t, stem, name, prefix, suffix):
    """The first of two co-located ends supplies their common heading."""
    if (not suffix or b.rows[j]["rule"] or b.events[j]["loan"] is None
            or b.events[j]["loan"] == b.events[n]["loan"] or b.site(j) != b.site(n)):
        return
    u = only(v for v in b.kind["Borrow"] if b.events[v]["loan"] == b.events[j]["loan"])
    if (u is None or b.events[j]["imaginary"] or not (trace := origin(b, u, j))
            or not continuous(b, u, j) or not (label := holder(b, u, trace[1]))
            or label == suffix or label not in names(b, u, j) or denotation(b, u, t.m) != name
            or not check_path(b, j, t.m, prefix) or not distinct(b, u, j, t.m, prefix, label)):
        return
    kind = "immutable" if b.events[u]["kind"] == "Shared" else "mutable"
    first = "the " + kind + " borrow of " + name + label + " ends"
    second = "T" + stem[1:]
    for seq, end in zip(t.words, (" here.", "."), strict=True):
        if seq != [(prefix, first + end), ("", second + end)]:
            return
    # The initial end has its own proof. Cite only the following end.
    return t.match(quote(second + " here."), quote(second + ".")), trace


def candidates(b, i, n, suffix):
    e = b.events[n]
    same = [j for j in b.peers(e["at"], "LoanEnd", e["place"])
            if b.events[j]["successor"] == e["successor"]]
    if len(same) not in (1, 2) or same[-1] != n:
        return
    kind = "immutable" if b.events[i]["kind"] == "Shared" else "mutable"
    for t in b.participants[b.events[n]["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or not re.fullmatch("[0-9]+[.][0-9]+", m.lane)
                or m.line != m.end or m.line != written_row(b, n) or not m.hit
                or m.endpoints != (m.handle, None) or b.d.stroke_lanes.get(m.id) != m.lane
                or not b.d.on_branch(m) or not (name := denotation(b, i, m))):
            continue
        pos = matched(b, n, m)
        if not pos or not check_path(b, n, m, pos[0]) or not distinct(b, i, n, m, pos[0], suffix):
            continue
        stem = "the " + kind + " borrow of " + name + suffix + " ends"
        if len(same) == 2:
            if both := pair(b, n, same[0], t, stem, name, pos[0], suffix):
                yield both[0], [*pos[1], *both[1]]
            continue
        # A lone Copy of an argument is covered by arrivals. Here a
        # single end needs the selector initializer or a discriminant.
        if len(pos[1]) == 1:
            continue
        hit = t.match(quote(stem + " here."), quote(stem + "."))
        if hit and unique(t, hit) and t.words[0][hit[1][0]][0] == pos[0]:
            yield hit, pos[1]


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.reasons[n] or b.rows[n]["rule"] or e["loan"] is None or e["imaginary"]
                or e["at"][1] or not b.root(e["place"]["local"]) or b.site(n)["macros"]
                or b.site(n)["lowering"] or b.site(n)["span"] != b.site(n)["callsite"]):
            continue
        bb = b.blocks[e["at"][0]]
        if len(bb["checked_targets"]) != 2 or len(bb["targets"]) != 1:
            continue
        i = only(u for k in LEND for u in b.kind[k] if b.events[u]["loan"] == e["loan"])
        if (i is None or not (via := origin(b, i, n)) or not continuous(b, i, n)
                or (suffix := holder(b, i, via[1])) is None or suffix not in names(b, i, n)):
            continue
        proof = only(candidates(b, i, n, suffix))
        if proof:
            hit, tests = proof
            b.record([n], [hit], "loan ends between the matched pattern and its arm body",
                     via=list(dict.fromkeys([*via, *tests])))
