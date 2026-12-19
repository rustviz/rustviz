"""An event after a failed while-let, or on each selected loop iteration.

Identify the loop by both the compiler test and the HIR pattern. One
edge returns to the switch. The other cannot. Follow the selected
normal paths to the operation and check the words on its own dot.
"""
import re

from rv3_borrows import formatting_macro, issue_store
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_destruction import empty
from rv3_inventory import loc, unoccupied
from rv3_link_branch_ends import decision
from rv3_link_call_ends import formatting_input
from rv3_link_issuance import reference
from rv3_link_o_boolmatch import close, ends, last, marks, phrase, starts
from rv3_link_o_boxonly import contrary
from rv3_link_o_lastuse import operand
from rv3_link_o_projections import binding
from rv3_observe import READS, only, quote
from rv3_paths import check_path, cycle, joint, loop_result, outcomes, written_row


def branch(b, case):
    _, _, k, to, _ = case
    bb = b.blocks[k]
    proof = decision(b, k, to)
    if (not proof or proof[0] != case or not bb["checked"] or bb["cleanup"] or not bb["real"]
            or bb["targets"] != bb["checked_targets"] or len(edges(b, bb["end"])) != 2):
        return
    return proof[1]


def header(b, case):
    """Recover both real successors and which one can repeat the test."""
    kind, tag, k, to, d = case
    if kind != "variant" or not cycle(b, k) or not (via := branch(b, case)):
        return
    bb = b.blocks[k]
    opposite = only(r for r, pos in edges(b, bb["end"]) if r != to and not pos)
    proof = decision(b, k, opposite) if opposite is not None else None
    if not proof or proof[1] != via or proof[0][0] != "variant" or cycle(b, to) == cycle(b, opposite):
        return
    other = proof[0][1]
    e = b.events[d]
    vs = e["variants"]
    if (tag == other or len(vs) != 2 or {v["name"] for v in vs} != {tag, other}
            or len({v["index"] for v in vs}) != 2 or len({v["tag"] for v in vs}) != 2
            or not e["input"] or e["place"] != bb["tested"]):
        return
    slot = e["input"]
    l = slot["local"]
    ty = b.v[l]["ty"]
    if slot["projection"]:
        if slot["projection"] != ["deref"] or not b.v[l]["ref"] or not ty.startswith("&mut "):
            return
        ty = ty[5:]
    if ty.startswith("std::option::Option<") and (
            {(v["index"], v["name"], v["tag"]) for v in vs} != {(0, "None", "0"), (1, "Some", "1")}):
        return
    test = b.sites[loc(bb["end"])]
    source = b.site(d)
    if test["macros"] or source["macros"]:
        return
    loops = [h for h in b.d.hir["cycle"] if h[4] == b.owner]
    repeat = cycle(b, to)
    producer = loop_result(b, case)
    if producer is not None:
        if (not repeat or tag != "Some" or other != "None" or source["span"] != test["span"]
                or source["lowering"] != ["Desugaring(ForLoop)"]
                or test["lowering"] != source["lowering"]
                or not (loop := only(h for h in loops if all(h[:2] == tuple(s["callsite"])
                                    for s in (source, test, b.site(producer)))))):
            return
        if not (loop[0] <= source["span"][0] < source["span"][1] <= loop[1]):
            return
        via.append(producer)
    else:
        if (test["span"] != test["callsite"] or source["span"] != source["callsite"]
                or test["lowering"] or source["lowering"]):
            return
        pat = only(w for w in b.d.hir["while_pattern"] if w[:2] == tuple(test["span"]))
        if not pat or not (loop := only(h for h in loops if h[:4] == pat[4:8])):
            return
        use = only(w for w in b.d.hir["test"] if w[4] == b.owner and w[6:10] == pat[:4]
                   and w[10:12] == tuple(source["span"]) and loop[0] < w[0] < w[1] < loop[1])
        if not use or not pat[1] <= use[10] < use[11] == use[1]:
            return
        if b.scratch(l):
            j = only(b.defs[l])
            if (slot["projection"] or j is None or b.events[j]["place"] != slot
                    or b.events[j]["k"] != "CallResult" or not b.reaches(j, d)
                    or b.site(j)["span"] != source["span"] or not call(b, j)):
                return
            via.append(j)
        elif bool(slot["projection"]) != b.v[l]["ref"] or not resolved_use(b, l, source["span"], True):
            return
    return loop, repeat, via


def covers(b, source, goal, switch, choices):
    """No successful arrival may reach a return or the next pass first."""
    pending = set()
    done = set()
    stack = [(source, False)]
    while stack:
        k, leave = stack.pop()
        if leave:
            pending.remove(k)
            done.add(k)
            continue
        if k == switch or k in pending or not b.blocks[k]["real"] or b.blocks[k]["cleanup"]:
            return False
        if k == goal or k in done:
            continue
        pending.add(k)
        targets = edges(b, b.blocks[k]["end"])
        if k in choices:
            targets = [x for x in targets if x == (choices[k], 0)]
        if not targets or any(step for _, step in targets):
            return False
        stack.append((k, True))
        stack.extend((j, False) for j, _ in targets)
    return True


def select(b, n):
    e = b.events[n]
    goal = e["at"][0]
    cases = outcomes(b, goal)
    selected = only((c, data) for c in cases if (data := header(b, c)))
    if not selected or contrary(b, n):
        return
    case, (loop, repeat, via) = selected
    k, to = case[2:4]
    if repeat != cycle(b, goal):
        return
    x, y = b.site(n)["callsite"]
    rest = [c for c in cases if c != case]
    if repeat:
        if not loop[0] <= x < y <= loop[1]:
            return
        for c in rest:
            p = branch(b, c)
            if not p or case not in outcomes(b, c[2]):
                return
            a, z = b.sites[loc(b.blocks[c[2]]["end"])]["callsite"]
            if not loop[0] <= a < z <= loop[1]:
                return
            via.extend(p)
    elif (rest or x < loop[1] or b.site(n)["lowering"] and not b.site(n)["macros"]
          or any(loop[1] <= h[0] < y and h[4] == b.owner for h in b.d.hir["cycle"])):
        return
    if not covers(b, to, goal, k, {c[2]: c[3] for c in rest}):
        return
    return case, loop, repeat, rest, via


def heading(b, n, info, t, head):
    case, _, repeat, rest, _ = info
    if not repeat:
        return not t.m.lane and head == "After the loop ends on " + case[1] + ", "
    if not check_path(b, n, t.m, head):
        return False
    if not rest:
        return head == "On each pass, "
    cond = re.fullmatch("On each pass where (.+), ", head)
    if cond:
        terms = cond[1].split(" and ")
        return len(terms) == len(rest) and joint(b, rest, terms)


def vacant(b, n, head, lane):
    e = b.events[n]
    p, at = e["place"], e["at"]
    if (p["projection"] or not e["normal"] or not e["glue"] or e["replace"]
            or b.blocks[at[0]]["end"] != at
            or edges(b, at) != [tuple(e["normal"])] or b.site(n)["span"] != b.site(n)["callsite"]
            or not unoccupied(b.raw, e, b.events, b.defs)
            or any(not r["cleanup"] and r["at"] == at for r in b.raw["runtime"])
            or any(i != n and b.events[i]["place"] == p and written_row(b, i) == written_row(b, n)
                   for i in b.kind["DropSite"])):
        return
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    for t, label in marks(b, n, lane):
        hit = empty(b, n, label, lambda x, y: phrase(t, head, x, y), graph)
        if hit:
            yield [n], [hit], "nothing left to drop", []


def item(b, n, info, t):
    """Tie a reused column to this loop's own HIR definition and use."""
    case, loop, repeat, rest, _ = info
    if not repeat or rest or case[1] != "Some":
        return
    e = b.events[n]
    l = e["place"]["local"]
    key = t.m.binding
    m = t.m
    v = b.v[l]
    pat = v.get("pattern")
    if (not binding(b, key, l) or key not in b.d.declared[m.handle] or not pat
            or m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end or m.lane
            or not on_site(b, n, m) or m.column != b.d.columns.get(m.handle)
            or m.symbols[0].partition("@")[0] != m.column or m.column != key.name
            or not loop[0] < pat["span"][0] <= key.start < key.stop <= pat["span"][1] < loop[1]
            or v["source"]["span"] != [key.start, key.stop] or pat["macros"] or v["guard_ref"]
            or e["place"]["projection"] or not v["user"]):
        return
    if pat["lowering"]:
        if (pat["lowering"] != ["Desugaring(ForLoop)"] or tuple(pat["callsite"]) != loop[:2]
                or b.d.loop_declarations.get((m.handle, key.line)) != key):
            return
    elif tuple(pat["span"]) != tuple(b.sites[loc(b.blocks[case[2]]["end"])]["span"]):
        return
    uses = [h for h in b.d.hir["use"] if h[4] == b.owner and h[5:7] == (key.start, key.stop)
            and h[-1] == key.name and loop[0] < h[0] < h[1] <= loop[1]]
    if (not any(h[:2] in b.d.tokens[m.handle] for h in uses)
            or any(u != key and u.body == b.body and loop[0] <= u.start < u.stop <= loop[1]
                   for u in b.d.declared[m.handle])):
        return
    a = only(b.defs[l])
    if (a is None or b.events[a]["place"] != e["place"] or b.events[a]["k"] != "Assignment"
            or case not in outcomes(b, b.events[a]["at"][0])
            or b.site(a)["span"] != [key.start, key.stop]):
        return
    j = only(b.peers(b.events[a]["at"], READS | {"Borrow"}))
    if j is None:
        return
    move = b.events[j]
    src = b.events[case[4]]["input"]
    if (src["projection"] or move["place"]["local"] != src["local"]
            or move["place"]["projection"][:2] != [dict(downcast=1), dict(field=0)]
            or not any(v["name"] == "Some" and v["index"] == 1 for v in b.events[case[4]]["variants"])):
        return
    if move["k"] == "Borrow":
        if issue_store(b, j) != a:
            return
    elif b.events[a]["op"] != "Use" or move["op"] != "Use":
        return
    return key.name, [a, j], uses


def per_item(b, n, info, t, head):
    data = item(b, n, info, t)
    if not data:
        return
    name, via, uses = data
    e = b.events[n]
    l = e["place"]["local"]
    loop = info[1]
    site = b.site(n)
    if any(j != n and b.events[j]["k"] == e["k"] and b.events[j]["place"] == e["place"]
           and written_row(b, j) == written_row(b, n) for j in b.users[l]):
        return
    if e["k"] == "ScopeEnd":
        if (site.get("ends_slot") != l or site["macros"] or b.source(n, "span") != "}"
                or site["span"][1] != loop[1] or site["lowering"] not in ([], ["Desugaring(ForLoop)"])
                or site["callsite"] != (list(loop[:2]) if site["lowering"] else site["span"])):
            return
        hit = phrase(t, head, quote(name + " goes out of scope."), quote(name + " leaves scope."))
        if hit:
            yield [n], [hit], "item scope ends", via
        return
    if not only(u for u in uses if u[:2] == tuple(site["span"])):
        return
    if e["k"] == "ReferenceLastUse":
        steps = operand(b, n)
        if not steps or not b.v[l]["ref"] or e["also_defines"]:
            return
        hit = phrase(t, head, quote("this is the last direct use of the reference in " + name + "."),
                     quote("last direct use of " + name + "."))
        if hit:
            yield [n], [hit], "final direct item use", [*via, *steps]
    if e["k"] != "Borrow" or not (mac := formatting_macro(b, n)):
        return
    a = reference(b, n)
    if a is None:
        return
    flow = only((c.result, data[1]) for j in b.kind["CallResult"] if (c := call(b, j))
                and (data := formatting_input(b, n, a, c)))
    if flow:
        stem = quote(mac[1] + "! borrows " + name + " immutably")
        hit = phrase(t, head, stem + r" for formatting\.", stem + r"\.")
        if hit:
            yield [n], [hit], "item formatter borrow", [*via, a, flow[0], *flow[1]]


def cursor(b, n, info, t, head):
    """A field of the current mutable item becomes the new cursor."""
    case, _, repeat, rest, _ = info
    if not repeat or case[1] != "Some":
        return
    q = b.events[n]
    l = q["place"]["local"]
    p = q["place"]["projection"]
    f = only(q["fields"])
    m = t.m
    key = m.binding
    site = b.site(n)
    a = reference(b, n)
    if (not f or q["kind"] != "Mut { kind: Default }" or q["loan"] is None or a is None
            or not b.events[a]["auto_ref"] or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or not binding(b, key, l) or not b.v[l]["ty"].startswith("&mut ")
            or not p or not isinstance(p[-1], dict) or p[-1].get("field", -1) < 0
            or p[:-1] != ["deref"] * (2 if b.v[l]["ty"].startswith("&mut std::boxed::Box<") else 1)
            or m.endpoints != (m.handle, None) or m.line != m.end or not on_site(b, n, m)
            or m.symbols[0].partition("@")[0] != m.column or column(b, l, m, field=True) != m.column
            or b.d.stroke_lanes.get(m.id, "") != m.lane or (rest and not m.lane)
            or any(j != n and b.events[j]["place"] == q["place"] and written_row(b, j) == m.line
                   for j in b.kind["Borrow"])):
        return
    name = key.name + "." + f
    if m.column not in (name, key.name):
        return
    x, y = site["span"]
    addr = only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, y))
    field = only(h for h in b.d.hir["field"] if h[4] == b.owner and x < h[0] < h[1] == y)
    if (not addr or not field or field[-1] != f or b.d.source[x:field[0]].strip() != b"&mut"
            or not only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == field[6:8]
                        and u[5:7] == (key.start, key.stop) and u[-1] == key.name)):
        return
    root = dict(local=l, projection=[])
    write = only(j for j in b.defs[l] if b.events[j]["place"] == root)
    if (write is None or b.site(write)["span"] != [key.start, key.stop]
            or case not in outcomes(b, b.events[write]["at"][0])):
        return
    u = only(b.peers(b.events[write]["at"], {"Borrow", "Move"}))
    if u is None:
        return
    origin = b.events[u]
    src = b.events[case[4]]["input"]
    if (origin["place"] != dict(local=src["local"], projection=src["projection"] + [dict(downcast=1), dict(field=0)])
            or not any(v["name"] == "Some" and v["index"] == 1 for v in b.events[case[4]]["variants"])):
        return
    if origin["k"] == "Borrow":
        if issue_store(b, u) != write or origin["kind"] != q["kind"]:
            return
    elif not origin["move_out"] or origin["copy_type"] or b.events[write]["op"] != "Use":
        return

    def sibling(j):
        op = b.events[j]
        path = op["place"]["projection"]
        if op["k"] == "ReferentWrite" and only(b.peers(op["at"], "Assignment", op["place"])) is None:
            return False
        return (op["k"] in READS | {"Assignment", "ReferentWrite"} and path[:-1] == p[:-1] and path != p
                and isinstance(path[-1], dict) and "field" in path[-1] and op.get("fields") != [f])

    if not b._reaches(write, n, sibling=sibling):
        return
    hit = phrase(t, head, quote("the mutable borrow of " + name + " starts here."),
                 quote(name + " borrowed (mutable)."))
    if hit:
        yield [n], [hit], "mutable item field borrow", [write, u, a]


def run(b):
    if not b.d.hir["cycle"] or not any("On each pass" in t.m.words[0] or "After the loop ends on" in t.m.words[0]
                                       for t in b.by_target.values()):
        return
    for kind, read in (("Borrow", starts), ("LoanEnd", ends), ("ReferenceLastUse", last),
                       ("ScopeEnd", close), ("DropSite", close)):
        for n in b.kind[kind]:
            l = b.events[n]["place"]["local"]
            if b.rows[n]["rule"] or b.reasons[n] or not b.root(l):
                continue
            info = select(b, n)
            if not info:
                continue
            proofs = []
            for t in b.participants[l]:
                m = t.m
                if m.role != "dot" or m.line != written_row(b, n) or not b.d.on_branch(m):
                    continue
                for head in dict.fromkeys(s for s, _ in t.words[0] if s.startswith(("On each pass", "After the loop ends on"))):
                    if not heading(b, n, info, t, head):
                        continue
                    parts = list(read(b, n, head, m.lane))
                    if not parts and kind == "DropSite":
                        parts = list(vacant(b, n, head, m.lane))
                    if not parts and info[2]:
                        parts = list(per_item(b, n, info, t, head))
                    if not parts and kind == "Borrow" and info[2]:
                        parts = list(cursor(b, n, info, t, head))
                    for ids, hits, mode, via in parts:
                        if any(hit[0] == t.target for hit in hits):
                            proofs.append((ids, hits, mode, via))
            if result := only(proofs):
                ids, hits, mode, via = result
                reason = " on a loop pass" if info[2] else " after loop exit"
                b.record(ids, hits, mode + reason, via=[*info[4], *via])
