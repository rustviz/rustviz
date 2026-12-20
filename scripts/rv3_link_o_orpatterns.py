"""A match guard can borrow two different enum payloads through one slot.

Resolve each alternative from its HIR token and its own discriminant
edge. The switch kills that alternative's loan on failure. On success
the end precedes a copy from the same field into the user binding.
"""
from dataclasses import dataclass

from rv3_borrows import erased
from rv3_contact import column
from rv3_end_origins import both_exits, switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_guards import origin, same_edge
from rv3_link_o_projections import binding
from rv3_observe import READS, only
from rv3_or_choices import choice
from rv3_paths import outcomes, written_row
from rv3_transfers import payload, using


@dataclass(frozen=True)
class Arm:
    label: str
    part: str
    name: str
    owner: int
    slot: int
    dest: int
    issue: int
    store: int
    write: int
    case: int
    entry: int
    failed: int
    passed: int
    tail: int
    via: tuple


def checked(b, k):
    bb = b.blocks[k]
    return bb["checked"] and bb["real"] and not bb["cleanup"]


def validate_test(b, i, g, fail, passed, first):
    """The tail expression uses the guard slot and supplies the SwitchInt."""
    e = b.events[fail]
    k = e["at"][0]
    bb = b.blocks[k]
    yes = b.events[passed]["at"][0]
    no = e["successor"][0]
    false = decision(b, k, no)
    true = decision(b, k, yes)
    issue = b.blocks[b.events[i]["at"][0]]
    if (issue["checked_targets"] != issue["targets"]
            or [x for x in issue["targets"] if not b.blocks[x[0]]["cleanup"]] != [[k, 0]]
            or b.pred[k, 0] != {tuple(issue["end"])}
            or not false or not true or false[1] != true[1] or false[0][:2] != ("bool", False)
            or true[0][:2] != ("bool", True) or bb["end"] != e["at"]
            or bb["switch"] != [["0", no]] or bb["otherwise"] != yes
            or bb["targets"] != bb["checked_targets"] or not checked(b, k)
            or any(b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"] for n in (fail, passed))
            or b.site(fail)["span"] != list(g[:2]) or b.site(passed)["span"] != [g[1]-1, g[1]]
            or b.d.source[g[1]-1:g[1]] != b"}" or g[:4] not in b.d.hir["block"]):
        return
    test, j = true[1]
    op = b.events[j]
    site = b.site(j)
    expr = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "binary"
                and list(h[:2]) == site["span"] and g[0] <= h[0] < h[1] <= g[1])
    if (not expr or expr[:4] not in b.d.hir["tail"] or site["callsite"] != site["span"]
            or site["macros"] or expr[2] != expr[3] or not g[2] < expr[2] < g[3]
            or op["op"] != "Operator" or op["operator"] != "Gt"
            or b.d.source[expr[7]:expr[10]].strip() != b">"
            or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:4] == expr[10:14])):
        return
    arg = only(b.peers(op["at"], READS))
    if arg is None:
        return
    load = b.definition(arg)
    read = using(b, load) if load is not None else None
    q = b.events[i]
    slot = q["store"]["local"]
    if read is None:
        return
    source = b.events[read]
    use = only(t for t in b.d.hir["use"] if t[4] == b.owner and t[:4] == expr[6:10])
    if (not use or use[5:7] != first or use[-1] != b.root(slot)
            or b.events[arg]["op"] != "Operator" or b.events[arg]["ordinal"] != 0
            or b.events[arg]["k"] != "Move" or not b.events[arg]["move_out"]
            or b.events[load]["op"] != "Use" or b.events[load]["place"] != b.events[arg]["place"]
            or not b.scratch(b.events[arg]["place"]["local"])
            or source["k"] != "Copy" or not source["copy_type"] or source["op"] != "Use"
            or source["place"] != dict(local=slot, projection=["deref"])
            or b.v[slot]["ty"] != "&" + source["type"]
            or source["type"] != b.events[arg]["type"] or source["type"] != b.events[load]["type"]
            or b.site(read) != b.site(load) or b.site(read)["span"] != list(use[:2])
            or b.site(test) != b.site(fail) or b.site(arg) != site or not b.reaches(i, read)):
        return
    return j, (read, load, arg, j, test)


def alternative(b, view, g, part, first):
    proof = origin(b, view)
    if not proof or proof[2] != g:
        return
    i, a, _, name, phrase, case, via = proof
    q = b.events[i]
    slot = q["store"]["local"]
    l = q["place"]["local"]
    item = payload(b, i)
    if not item or not name or not case or not b.root(l) or not b.v[l]["arg"] or b.defs[l] or len(via) != 2:
        return
    selected, offset, v, field, rest = item
    start, entry = selected[2:4]
    test, disc = via
    site = b.site(i)
    leaf = b.d.source[part[8]:part[9]].decode()
    if (offset or rest or field != 0 or v["arity"] != 1 or v["name"] != case
            or phrase != f"the {case} part of " or leaf != f"{b.v[l]['ty']}::{case}({name})"
            or q["place"]["projection"] != [dict(downcast=v["index"]), dict(field=0)]
            or b.events[disc]["input"] != dict(local=l, projection=[])
            or outcomes(b, q["at"][0]) != [selected] or b.events[a]["op"] != "Ref"
            or b.v[slot]["ty"] != erased(b.events[a]["type"])
            or site != b.site(a) or site != b.site(view) or site["callsite"] != site["span"]
            or b.source(i) != name or not part[8] <= site["span"][0] < site["span"][1] <= part[9]
            or not 0 <= q["loan"] < len(b.raw["loans"])
            or any(val != q.get(key) for key, val in b.raw["loans"][q["loan"]].items())):
        return
    arm = b.blocks[entry]
    actual = q["at"][0]
    if (not all(checked(b, k) for k in (start, entry, actual))
            or b.blocks[start]["checked_targets"] != b.blocks[start]["targets"]
            or b.pred[entry, 0] != {tuple(b.blocks[start]["end"])}
            or b.pred[actual, 0] != {tuple(arm["end"])} or arm["targets"] != [[actual, 0]]
            or b.sites[loc(arm["end"])]["span"] != list(part[8:10])):
        return
    ends = both_exits(b, i, g)
    if (not ends or any(not continuous(b, i, u) or not same_edge(b, i, u) for u in ends)
            or {j for j in b.kind["LoanEnd"] if b.events[j]["loan"] == q["loan"]
                and not b.events[j].get("imaginary")} != set(ends)):
        return
    fail = only(j for j in ends if switch(b, j))
    passed = only(j for j in ends if not switch(b, j))
    if fail is None or passed is None or not (tail := validate_test(b, i, g, fail, passed, first)):
        return
    fk = b.events[fail]["successor"][0]
    pk, pos = b.events[passed]["successor"]
    if (not checked(b, fk) or not checked(b, pk) or b.pred[fk, 0] != {tuple(b.events[fail]["at"])}
            or b.sites[loc(b.blocks[fk]["end"])]["span"] != list(part[8:10])
            or b.blocks[pk]["targets"] != b.blocks[pk]["checked_targets"]):
        return
    read = only(b.peers([pk, pos+1], READS))
    picked = choice(b, read) if read is not None else None
    if (not picked or picked.name != name or picked.read != read or picked.label != ("first", "second")[part[2]]
            or (picked.start, picked.stop) != g[7:9] or b.site(read) != site
            or b.events[read]["k"] != "Copy" or not b.events[read]["copy_type"]
            or b.events[read]["place"] != q["place"] or b.events[read]["fields"] != q["fields"]
            or "&" + b.events[read]["type"] != b.v[slot]["ty"] or b.v[picked.local]["ty"] != b.events[read]["type"]
            or b.events[picked.write]["op"] != "Use" or b.events[picked.write]["successor"] is not None):
        return
    return Arm(picked.label, phrase, name, l, slot, picked.local, i, a, picked.write, start, entry,
               fail, passed, tail[0], (disc, test, i, a, view, *tail[1], picked.write, read))


def paths(b, g, parts):
    """Follow the real edge into the fallback arm, excluding false edges."""
    x, y = parts
    if ((x.owner, x.slot, x.dest, x.name, x.case) != (y.owner, y.slot, y.dest, y.name, y.case)
            or x.part == y.part or x.entry == y.entry or x.issue == y.issue
            or sorted((x.store, y.store)) != sorted(b.defs[x.slot])
            or sorted((x.write, y.write)) != sorted(b.defs[x.dest])):
        return
    leg = b.d.legs.get((b.owner, f"{g[5]}.{g[6]+1}"))
    arm = b.d.legs.get((b.owner, f"{g[5]}.{g[6]}"))
    if (not leg or not arm or leg[-1] != "match" or leg[4:8] != arm[4:8]
            or b.d.source[leg[8]:leg[9]] != b"_" or arm[8:10] != g[7:9]
            or any(t[4:7] == (b.owner, g[5], g[6]+1) for t in b.d.hir["guard"])):
        return
    fallback = b.blocks[x.case]["otherwise"]
    if (fallback is None or not checked(b, fallback)
            or b.sites[loc([fallback, 0])]["span"] != list(leg[:2])
            or b.blocks[fallback]["checked_targets"] != b.blocks[fallback]["targets"]):
        return
    success = set()
    for a, other in ((x, y.entry), (y, fallback)):
        failed = b.blocks[b.events[a.failed]["successor"][0]]
        passed = b.blocks[b.events[a.passed]["at"][0]]
        dest = only(passed["targets"])
        if (failed["targets"] != [[fallback, 0]] or failed["checked_targets"] != [[fallback, 0], [other, 0]]
                or b.blocks[a.entry]["checked_targets"] != [*b.blocks[a.entry]["targets"], [other, 0]]
                or not dest or not checked(b, dest[0]) or b.sites[loc(dest)]["span"] != list(arm[:2])
                or b.blocks[dest[0]]["checked_targets"] != b.blocks[dest[0]]["targets"]):
            return
        success.add(tuple(dest))
    return len(success) == 1


def position(d, m):
    """The failure dot can be inside a hollow rail, away from its ends."""
    el = only(e for e in d.panel.iter() if e.get("data-rv-id") == m.id)
    if (el is None or el.get("transform") or el.get("data-hash") != m.handle
            or el.get("data-rv-var") != m.symbols[0] or el.get("data-rv-leg", m.lane) != m.lane):
        return
    circle = only(q for q in el.iter() if q.tag.rsplit("}", 1)[-1] == "circle")
    if circle is None or circle.get("transform"):
        return
    try:
        x, y = float(circle.get("cx")), float(circle.get("cy"))
        if d.physical.get(int(el.get("data-rv-line"))) != m.line or d.baselines.get(m.line) != y+5:
            return
        sides = []
        for stroke, rail in d.strokes:
            if (stroke.handle != m.handle or stroke.role != "branch_line" or stroke.lane != m.lane
                    or stroke.binding != m.binding or not stroke.line <= m.line <= stroke.end
                    or rail.get("transform") or "hollow" not in rail.get("class", "").split()
                    or rail.get("x1") is None or rail.get("x2") != rail.get("x1")):
                continue
            a, f, z = (float(rail.get(k)) for k in ("x1", "y1", "y2"))
            if f <= y <= z:
                sides.append((a, f, z))
    except (TypeError, ValueError):
        return
    if any(a < x and (2*x-a, f, z) in sides for a, f, z in sides):
        return x


def centered(b, left, right):
    a, z = (b.by_target[j].m for j in (left, right))
    d = b.d
    if a.handle != z.handle or a.binding != z.binding or a.handle not in d.axes:
        return
    h = only(m for m in d.marks if m.role == "header" and m.handle == a.handle)
    if (not h or not h.hit or h.binding != a.binding or h.symbols != a.symbols
            or h.column != a.column or h.words != [h.column + ", immutable parameter"] * 2):
        return
    node = only(q for q in d.panel.iter() if q.get("data-rv-id") == h.id)
    if (node is None or node.get("transform") or node.get("data-hash") != h.handle
            or node.get("data-rv-var") != h.symbols[0] or "".join(node.itertext()).strip() != h.column):
        return
    try:
        axis = float(node.get("x"))
    except (TypeError, ValueError):
        return
    x, y = position(d, a), position(d, z)
    return (x is not None and y is not None and x < axis < y
            and axis == d.axes[h.handle] == (x+y)/2)


def endpoint(b, g, parts, passed):
    one = parts[0]
    line = only({written_row(b, a.passed if passed else a.tail) for a in parts})
    matches = []
    for t in b.lines[line]:
        m = t.m
        if (not m.hit or m.role != "dot" or not m.binding or m.line != m.end
                or m.lane != f"{g[5]}.{g[6] + int(not passed)}" or not b.d.on_branch(m)
                or m.endpoints != (m.handle, None) or not binding(b, m.binding, one.owner)
                or m.symbols != (m.binding.name, "") or m.column != m.binding.name
                or b.d.columns.get(m.handle) != m.column or position(b.d, m) is None):
            continue
        use = only(h for h in b.d.hir["use"] if h[4] == b.owner
                   and list(h[:2]) == b.site(one.via[0])["span"])
        if (not use or use[5:7] != (m.binding.start, m.binding.stop) or use[-1] != m.binding.name
                or not {use[:2], use[5:7]} <= b.d.tokens[m.handle]
                or column(b, one.owner, m) != m.column):
            continue
        expected = [[], []]
        for a in parts:
            cue = f"If the guard {'passes' if passed else 'fails'} for the {a.label} pattern, "
            src = a.part + m.column
            expected[0].append((cue, f"the immutable borrow of {src} ends here."))
            expected[1].append((cue, f"the immutable borrow of {src} ends."))
            if passed:
                expected[0].extend([(cue, f"this copies {src}."),
                                    (cue, f"this provides a copy of {src} for {a.name}.")])
                expected[1].extend([(cue, f"copy from {src}."),
                                    (cue, f"a copy of {src} supplies {a.name}.")])
        if t.words == expected:
            matches.append(t.target)
    return only(matches)


def run(b):
    if not b.kind["GuardView"] or not b.d.hir.get("or_part"):
        return
    for g in b.d.hir["guard"]:
        if g[4] != b.owner:
            continue
        alts = sorted(r for r in b.d.hir["or_part"] if r[0] == b.owner and r[4:6] == g[7:9])
        if len(alts) != 2 or [t[2:4] for t in alts] != [(0, 2), (1, 2)] or alts[0][1] != alts[1][1]:
            continue
        views = [only(v for v in b.kind["GuardView"] if r[8] <= b.site(v)["span"][0]
                      < b.site(v)["span"][1] <= r[9]) for r in alts]
        if None in views:
            continue
        first = tuple(b.site(views[0])["span"])
        parts = [alternative(b, v, g, r, first) for v, r in zip(views, alts)]
        if not all(parts) or not paths(b, g, parts):
            continue
        fail = endpoint(b, g, parts, False)
        passed = endpoint(b, g, parts, True)
        if fail is None or passed is None or not centered(b, passed, fail):
            continue
        for j, a in enumerate(parts):
            ids = (a.failed, a.passed)
            if all(not b.rows[n]["rule"] and not b.reasons[n] for n in ids):
                b.record(ids, [(fail, [j, 1], [j, 1]), (passed, [3*j, 1], [3*j, 1])],
                         "guard of each selected alternative releases its payload on both outcomes", via=a.via)
