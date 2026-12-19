"""A whole binding consumed by a call before a branch or replacement.

Source state and the call arrow are different receipts. The dot can
occupy the lane of a guard or a condition while the arrow is on the
header. If the text promises restoration by this assignment, require
the RHS call and the actual subsequent store to the very same binding.
"""
from rv3_contact import anchors, qualifier
from rv3_inventory import loc
from rv3_link_branch_products import record
from rv3_link_consumed import destinations, linked, passage
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_observe import only, quote
from rv3_paths import check_path, lowered, outcomes, written_row
from rv3_transfers import arrow_phrase
from rv3_writes import written


def carrier(b, c, n, m, cue, restored):
    if (m.role != "dot" or m.endpoints != (m.handle, None)
            or m.line != m.end or m.line != written_row(b, n)):
        return
    if restored:
        return dot(b, n, m)
    if (not m.lane or "/" in m.lane or not cue or cue == "On this path, "
            or not any(s.handle == m.handle and s.lane == m.lane and s.role == "branch_line"
                       and s.line <= m.line <= s.end for s, _ in b.d.strokes)):
        return
    x, y = c.written[:2]

    def identifies(h):
        return h[4] == b.owner and m.lane == f"{h[5]}.{h[6]}"

    leg = only(h for h in b.d.hir["leg"] if identifies(h))
    cases = outcomes(b, b.events[n]["at"][0])
    if not cases:
        return
    if leg and leg[7] <= x < y <= leg[8]:
        if leg[-1] == "match":
            return only(g for g in b.d.hir["guard"] if identifies(g) and g[7:9] == leg[11:13]
                        and g[0] <= x < y <= g[1] and g[2] <= m.line <= g[3])
        if (leg[-1] == "if" and leg[6] == 0 and leg[11] <= x < y <= leg[12]
                and leg[13] <= m.line <= leg[14]):
            return only(op for op in b.d.hir["operation"] if op[4] == b.owner and op[-1] == "binary"
                        and leg[11] <= op[0] < op[1] <= leg[12] and op[10] <= x < y <= op[11]
                        and b.d.source[op[7]:op[10]].strip() == b"&&")
        return
    # The right operand of a short circuit expression can itself be a
    # block containing the consuming call. Verify the left test and edge.
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "binary"
              and m.lane == f"{h[5]}.0" and h[10] <= x < y <= h[11])
    if op and b.d.source[op[7]:op[10]].strip() == b"&&":
        return only(case for case in cases if case[:2] == ("bool", True)
                    and b.sites[loc(b.blocks[case[2]]["end"])]["span"] == list(op[6:8]))
    question = only(h for h in b.d.hir["lowered"] if identifies(h)
                    and h[-2:] == ("question", "Continue") and h[8] < x)
    if question:
        return only(case for case in cases if case[:2] == ("variant", "Continue")
                    and lowered(b, case, "QuestionMark") and b.site(case[4])["span"] == list(question[7:9]))


def restores(b, n, c, key):
    p = b.events[n]["place"]
    x, y = c.written[:2]
    for w in b.defs[p["local"]]:
        if b.events[w]["place"] != p or not path_to(b, c.result, w):
            continue
        op = written(b, w)
        if (op and op[-1] == "assign" and op[10] <= x < y <= op[11]
                and not any(i != w and b.events[i]["place"] == p
                            and op[10] <= b.site(i)["span"][0] < b.site(i)["span"][1] <= op[11]
                            for i in b.defs[p["local"]])
                and only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == op[6:8]
                         and u[5:7] == (key.start, key.stop) and u[-1] == key.name)):
            yield w


def loss(b, c, n, t, src, fn):
    m = t.m
    mutable = origin(b, n, m, m.binding)
    if mutable is None:
        return
    term = "resource" if b.events[n]["repr"]["glue"] else "value"
    start = quote(f"{src}’s {term} has moved into {fn}.")
    brief = quote(f"{src} moved into {fn}.")
    forms = [("", "", [])]
    if mutable:
        forms.append((" until you assign it a new value", " until reassigned", []))
        end = only(restores(b, n, c, m.binding))
        if end is not None:
            forms.append((" until this assignment gives it a new value",
                          " until this assignment restores it", [end]))
    for long, short, via in forms:
        hit = t.match([start, quote(f"You can’t use {src}{long}.")],
                      [brief, quote(f"Unusable{short}.")], context=qualifier(b, n))
        head = agreement(t, hit)
        if head is not None and carrier(b, c, n, m, head, via):
            yield hit, head, via


def delivery(b, n, a, l, c):
    slot = b.events[a]["ordinal"]
    for symbol, goal in destinations(b, c, slot, n):
        for arrow in b.overlays[0, l]:
            if arrow.m.lane:
                continue
            src = linked(b, n, c, l, arrow.m, symbol, False)
            if not src:
                continue
            to = arrow.match(*arrow_phrase(b, n, src, goal), context=qualifier(b, a))
            head = agreement(arrow, to)
            if head is None or head == "On this path, " or not check_path(b, n, arrow.m, head):
                continue
            for t, label in anchors(b, l):
                if t.m.handle != arrow.m.endpoints[0] or label != src or arrow.m.line != t.m.line:
                    continue
                for hit, cue, via in loss(b, c, n, t, src, symbol):
                    if head == cue:
                        yield [hit, to], [c.result, *via]


def move_calls(b):
    if not any(t.m.role == "dot" and " has moved into " in t.m.words[0] for t in b.target):
        return
    for i in b.kind["Assignment"]:
        if not (step := passage(b, i)):
            continue
        n, a, l, c = step
        temp = b.events[i]["place"]
        if (not ordinary(b, c) or not b.scratch(temp["local"]) or temp["projection"]
                or b.events[a]["place"] != temp or b.site(a) != c.site or b.site(i) != b.site(n)
                or b.events[i]["unsize_slice"] or not path_to(b, i, a)
                or any(j != n and b.events[j]["k"] == "Move" and b.events[j]["place"] == b.events[n]["place"]
                       and written_row(b, j) == written_row(b, n) for j in b.users[l])):
            continue
        proof = only(delivery(b, *step))
        if proof:
            refs, via = proof
            record(b, [n, i, a], refs, "consuming call with an identified source state", via)
