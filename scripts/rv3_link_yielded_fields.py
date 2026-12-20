"""The fields of a tuple returned by a loop or a continuing if arm.

Follow each nested path from its source to the pattern. When extraction
is shown at the yield, keep its receipt at the end of the let separate.
"""
from rv3_arguments import sole
from rv3_borrows import mut_required
from rv3_contact import anchors, lane
from rv3_link_branch_products import condition
from rv3_link_break_products import yielded as assigned_yield
from rv3_link_conditional_moves import moves
from rv3_link_destructure import landing
from rv3_link_joins import named
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, clause
from rv3_link_tuple_paths import describe, fields, selected
from rv3_link_updates import dot
from rv3_literals import staged, written
from rv3_observe import READS, only, quote
from rv3_paths import written_row
from rv3_receipts import binding_end
from rv3_transfers import noncopy


def yielded(b, g, q):
    h = g.initializer
    x, y = b.site(q.event)["span"]
    s = b.v[q.local]["source"]
    if (not s["span"] == s["callsite"] == list(h[:2]) or s["macros"]
            or not h[0] < x < y < h[1] or b.site(q.event)["callsite"] != [x, y]
            or h[3] != h[9] or not h[8] < written_row(b, q.event) < h[9]
            or not path_to(b, q.event, g.read)):
        return
    loop = only(v for v in b.d.hir["cycle"] if v[4] == b.owner and v[:4] == h[:4])
    if loop:
        jump = only(j for j in b.d.hir["jump"] if j[4] == b.owner and j[6:] == (loop[5], "break"))
        if (jump and jump[:4] + h[:4] in b.d.hir["exits"]
                and loop[6] < jump[0] < x < y == jump[1] < loop[7]
                and jump[2] == jump[3] == written_row(b, q.event)):
            return "loop"
        return
    arms = [a for a in b.d.hir["leg"] if a[4] == b.owner and a[7:9] == h[:2]]
    arm = only(a for a in arms if a[0] <= x < y <= a[1])
    if arm and len({a[5] for a in arms}) == 1 and sorted(a[-1] for a in arms) == ["else", "if"]:
        return arm[-1]


def origin(b, top, path):
    q = top
    via = [q.event]
    for field in path[:-1]:
        if not field.isdecimal():
            return
        pos = int(field)
        j = q.operands.get(pos)
        a = b.definition(j) if j is not None else None
        if (a is None or a in via or not noncopy(b.events[j]) or sole(b, a, READS) != j
                or b.events[j]["type"] != b.events[a]["type"] or b.events[j]["place"] != b.events[a]["place"]
                or b.site(j) != b.site(q.event) or b.site(a)["span"] != q.members[pos]
                or not path_to(b, a, j)):
            return
        q = written(b, a)
        if not q or q.shape["kind"] != "tuple":
            return
        via.extend((j, a))
    if not path[-1].isdecimal():
        return
    pos = int(path[-1])
    route = staged(b, q, pos)
    if not route:
        return
    n, a, j = route
    if (not path_to(b, n, j) or b.site(j) != b.site(q.event)
            or b.events[j]["place"] != b.events[a]["place"] or b.events[j]["fields"]
            or not noncopy(b.events[j]) or not b.scratch(b.events[j]["place"]["local"])):
        return
    proof = only(moves(b, a))
    if (proof and proof[0] == n and anchored(b, proof[1].m)
            and proof[1].m.symbols[0].partition("@")[0] == proof[1].m.column
            and tuple(b.site(n)["span"]) in b.d.tokens[proof[1].m.handle]):
        return route, proof, via


def captions(b, g, q, path, proof, source):
    n, src, label, cue, loss = proof
    if (cue == "On this path, " or source != "loop" and not cue
            or not condition(b, q.event, src.m, cue) or not dot(b, q.event, src.m)):
        return
    end = g.initializer[9]
    desc = describe("a temporary tuple", path)
    dst = b.events[g.final]["place"]["local"]
    for t, name in anchors(b, dst):
        m = t.m
        key = m.binding
        if (m.line != end or m.end != end or m.endpoints != (m.handle, None)
                or m.symbols[0].partition("@")[0] != m.column or not anchored(b, m)
                or not lane(b, g.final, m) or b.d.decls.get(key) != g.initializer[6:10]
                or binding_end(b, g.final, key) != end or not condition(b, n, m, cue)
                or (key.start, key.stop) != tuple(b.site(g.final)["span"])):
            continue
        start = preparation(src, cue, label, name)
        receipt = clause(t, cue, [quote(f"{name} now owns a String."),
                                  quote(f"{name} receives the value moved from {label}.")],
                         [quote(f"{name} owns a String."),
                          quote(f"Store the value moved from {label} in {name}.")])
        if not start or not receipt:
            continue
        what = "[Mm]" + quote(f"ove from {desc}.")
        for s in b.participants[dst]:
            if s.m.handle != m.handle or s.m.binding != key or s.m.symbols != m.symbols or s.m.column != name:
                continue
            if s != t and (not dot(b, q.event, s.m) or not condition(b, q.event, s.m, cue)):
                continue
            edge = clause(s, cue, what, what)
            if edge:
                yield [loss, start, edge, receipt]


def replacement(b, g):
    """A break can feed an existing binding through two hidden slots.

    Check the overwrite on the success edge to establish the landing.
    The drop and its runtime occurrence remain independent events.
    """
    item = assigned_yield(b, g)
    if not item:
        return
    q, pos = item
    if q.shape["kind"] != "tuple" or yielded(b, g, q) != "loop":
        return
    data = origin(b, q, [str(pos)])
    if not data:
        return
    route, (_, src, label, cue, loss), _ = data
    w = b.events[g.final]
    p = w["place"]
    l = p["local"]
    span = tuple(b.site(g.final)["span"])
    site = only(n for n in b.users[l] if b.events[n]["k"] == "DropSite" and b.events[n]["place"] == p
                and b.events[n]["normal"] == w["at"] and b.site(n) == b.site(g.final))
    if (site is None or cue or p["projection"] or not path_to(b, g.read, site)
            or not dot(b, q.event, src.m)
            or any(i != g.final and g.initializer[6] <= b.site(i)["span"][0] < g.initializer[7] for i in b.defs[l])):
        return
    d = b.events[site]
    if (not d["replace"] or not d["drop_live"] or not d["tracked"] or d["absent"]
            or d["initialized"] != [p] or d["glue_paths"] != [p] or not d["glue"]
            or not only(r for r in b.raw["runtime"] if r["at"] == d["at"] and r["place"] == p
                        and not r["cleanup"] and r["glue"] and r["guard"] is None)):
        return
    row = g.initializer[3]
    for t, name in anchors(b, l):
        m = t.m
        if (m.line != row or m.end != row or m.endpoints != (m.handle, None)
                or not lane(b, g.final, m) or not anchored(b, m) or m.symbols[0].partition("@")[0] != name
                or span not in b.d.tokens[m.handle] or not mut_required(b, m, p)):
            continue
        intro = preparation(src, cue, label, name)
        tail = quote(f"the replacement String (requires mut on {name}).")
        saved = clause(t, cue, [quote(f"Rust drops the old value in {name} before replacing it."),
                                quote(f"{name} receives the value moved from {label}."),
                                quote(f"{name} now owns ") + tail],
                       [quote(f"Old value in {name} dropped."), quote(f"Store the value moved from {label} in {name}."),
                        quote(f"{name} owns ") + tail])
        if intro and saved:
            b.record([*route, *g.steps], [loss, intro, saved], "tuple field from a break replaces a binding",
                     via=[q.event, site], rows={row: "end of this loop expression"})
            break


def preparation(src, cue, label, name):
    return clause(src, cue, ["[Tt]" + quote(f"his moves {label} into a temporary."),
                             quote(f"The assignment to {name} uses that value.")],
                  quote(f"{label} moves into a temporary for {name}."))


def complete(b, group):
    """All fields must have distinct input and extraction evidence."""
    q = group[0][0]
    if len(group) != q.shape["arity"] or len(q.operands) != len(group):
        return
    members = [j for _, ids, _ in group for j in ids]
    if (len(set(members)) != len(members) or not set(q.operands.values()) <= set(members)
            or any(len({refs[k][0] for _, _, refs in group}) != len(group) for k in (0, 3))):
        return
    citations = [r for _, _, refs in group for r in refs]
    rows = {b.by_target[refs[3][0]].m.line for _, _, refs in group}
    if len(rows) == 1:
        b.record([q.event], citations, "all tuple fields yielded and received", via=members,
                 rows={rows.pop(): "end of this let initializer"})


def yielded_fields(b):
    groups = {}
    for i in b.kind["Assignment"]:
        if b.events[i]["type"] != "std::string::String":
            continue
        g = named(b, i)
        if not g:
            if b.v[b.events[i]["place"]["local"]].get("lhs") and (g := landing(b, i)):
                replacement(b, g)
            continue
        l = b.events[g.read]["place"]["local"]
        a = only(b.defs[l])
        q = written(b, a) if a is not None else None
        if not q or q.shape["kind"] != "tuple":
            continue
        path = fields(b, q, g.read)
        if not path or not selected(b, q, g.read, path):
            continue
        source = yielded(b, g, q)
        data = origin(b, q, path)
        if not source or not data:
            continue
        route, proof, via = data
        cites = only(captions(b, g, q, path, proof, source))
        if cites:
            before = len(b.conclusions)
            b.record([*route, *g.steps], cites, "tuple field yielded to a let binding", via=via,
                     rows={g.initializer[9]: "end of this let initializer"})
            if len(path) == 1 and len(b.conclusions) > before:
                groups.setdefault(a, []).append((q, (*route, *g.steps), cites))
    for group in groups.values():
        complete(b, group)
