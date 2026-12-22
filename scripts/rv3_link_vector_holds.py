"""Resolve 'this reference' to one adjacent, proven loan on the same dot.

The hidden adjustment has no name in either caption. Follow its exact
place and use through the field or array operand. Neither sentence in
isolation identifies both the source and the destination.
"""
from rv3_arguments import sole
from rv3_borrows import issue_store, mut_required
from rv3_contact import on_site
from rv3_link_branch_products import condition
from rv3_link_issuance import subject
from rv3_link_prepared_refs import anchored
from rv3_link_supplied_refs import input_store
from rv3_link_updates import dot
from rv3_observe import LEND, READS, only
from rv3_paths import written_row
from rv3_boolean_arm import either_test


def holding(b, t, maker, idx, src, adjustment, fields=()):
    m, target = t.m, t.target
    if not m.hit or any(len(words) != 2 for words in t.words):
        return
    q = b.events[src]
    p = q["place"]
    l = p["local"]
    if (src == adjustment or p["projection"] or not b.root(l)
            or q["kind"] not in ("Shared", "Mut { kind: Default }")
            or q["loan"] is None or len(fields) > 1 or any(not f.isidentifier() for f in fields)
            or only(i for i in b.users[l] if b.events[i]["k"] in LEND
                    and written_row(b, i) == m.line) != src):
        return
    first = issue_store(b, src)
    last = issue_store(b, adjustment)
    if first is None or last is None:
        return
    operand = sole(b, last, READS)
    if (operand is None or b.events[operand]["k"] != "Move"
            or b.events[operand]["op"] != "Aggregate" or b.definition(operand) != last
            or input_store(b, operand, last, operand) != (src, first, adjustment)):
        return
    # A call target can mirror its dot in the viewer. Never use it in
    # place of a missing or damaged source dot.
    if m.role == "call":
        t = only(u for u in b.participants[l] if u.m.role == "dot" and u.m.handle == m.handle
                 and u.m.line == m.line and u.m.lane == m.lane and u.words == t.words)
        if not t:
            return
    point = t.m
    name = subject(b, src, point)
    cue = t.words[0][0][0]
    if (not name or not point.hit or not anchored(b, point) or not dot(b, src, point)
            or point.symbols[0].partition("@")[0] != name or point.symbols[1]
            or cue == "On this path, "
            or any(not on_site(b, i, point) or not (
                       condition(b, i, point, cue) or either_test(b, i, point, cue))
                   for i in (src, adjustment, operand, maker))):
        return
    shared = q["kind"] == "Shared"
    kind = "immutable" if shared else "mutable"
    needs = not shared and mut_required(b, point, p)
    long = f" (requires mut on {name})" if needs else ""
    short = f", requires mut on {name}" if needs else ""
    start = "the" if cue else "The"
    part = f"Field {fields[0]} of " if fields else ""
    full = "element" if part else "Element"
    brief = "vector" if part else "Vector"
    if t.words != [
        [(cue, f"{start} {kind} borrow of {name} starts here{long}."),
         ("", f"{part}{full} {idx} of the new vector holds this reference.")],
        [(cue, f"{name} borrowed ({kind}{short})."),
         ("", f"{part}{brief} element {idx} holds this reference.")],
    ]:
        return
    return target, [0, 2], [0, 2]
