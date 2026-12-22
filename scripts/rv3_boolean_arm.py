"""Independent short-circuit checks for effects inside a selected body."""
import re

from rv3_observe import only
from rv3_paths import direct_outcome, fits


def arrivals(b, goal):
    """Recover every last switch on a normal entry to the block."""
    todo = [goal]
    seen = set()
    found = set()
    while todo:
        k = todo.pop()
        if k in seen or not k or b.blocks[k]["cleanup"] or not b.blocks[k]["real"]:
            return
        seen.add(k)
        incoming = b.pred.get((k, 0))
        if not incoming:
            return
        for previous, pos in incoming:
            block = b.blocks[previous]
            if block["end"] != [previous, pos] or k in block.get("invalid", ()):
                return
            edges = [(t, j) for t, j in block["targets"] if not b.blocks[t]["cleanup"]]
            if edges == [(k, 0)] and not block.get("switch"):
                todo.append(previous)
            elif (len(edges) == 2 and (case := direct_outcome(b, previous, k))
                  and case[0] == "bool"):
                found.add(case)
            else:
                return
    return found


def either_test(b, i, m, cue):
    """Two paths reach an if body via || or an else body via &&.

    Check the exact typed switches, the opposite edge leading into
    the second one, the written operands and the arm of this dot.
    """
    from rv3_departures import routes
    from rv3_inventory import loc
    match = re.fullmatch(r"When (\w+ is (true|false)) or (\w+ is \2), ", cue)
    if not match or not b.d.on_branch(m):
        return False
    paths = routes(b.d, b.raw)
    if m.lane:
        leg = paths.scopes.get(m.lane.split("/")[-1])
    elif b.events[i]["k"] == "ReferenceLastUse" and m.role == "dot":
        # A straight reference column has no fork of its own. The one
        # enclosing HIR arm must contain this exact compiler operation,
        # in this body. The two MIR switches are checked below as usual.
        a, z = b.site(i)["callsite"]
        leg = only(t for t in paths.scopes.values()
                   if t[0] <= a < z <= t[1] and t[2] <= m.line <= t[3])
    else:
        return False
    truth = match[2] == "true"
    if (not leg or leg[12] != ("if" if truth else "else")
            or not paths.lane(m, b.site(i)["callsite"])):
        return False
    expr = only(h for h in b.d.hir["operation"]
                if h[4] == b.owner and h[-1] == "binary" and h[:2] == leg[8:10])
    if not expr or b.d.source[expr[7]:expr[10]].strip() != (b"||" if truth else b"&&"):
        return False
    cases = arrivals(b, b.events[i]["at"][0])
    if not cases or len(cases) != 2 or not all(c[1] == truth for c in cases):
        return False
    def selected(operand, term):
        return only(c for c in cases
                    if tuple(b.sites[loc(b.blocks[c[2]]["end"])]["span"]) == operand
                    and fits(b, term, c))
    first = selected(expr[6:8], match[1])
    second = selected(expr[10:12], match[3])
    if not first or not second or first[2] == second[2]:
        return False
    other = only(t for t, pos in b.blocks[first[2]]["targets"] if not pos and t != first[3])
    opposite = direct_outcome(b, first[2], other) if other is not None else None
    return bool(opposite and opposite[:2] == ("bool", not truth)
                and arrivals(b, second[2]) == {opposite})


def current_reference(drawing, mark, sentence):
    """Link both clauses to the slot's final actual read in this arm.

    A call icon may mirror the reference dot. It must display both
    sentences and be anchored to the very same declaration and row.
    """
    from rv3_boundaries import related_input
    from rv3_contact import column, on_site
    from rv3_observe import Body
    if mark.role not in ("dot", "call") or mark.line != mark.end or not mark.hit:
        return False
    m = mark
    if mark.role == "call":
        m = only(d for d in drawing.marks if d.role == "dot" and d.hit
                 and (d.line, d.end, d.handle, d.lane, d.words) ==
                     (mark.line, mark.end, mark.handle, mark.lane, mark.words))
        if not m or mark.binding and mark.binding != m.binding:
            return False
    key = m.binding
    if not key or key.body not in drawing.bodies:
        return False
    b = Body(drawing, drawing.bodies[key.body], [])
    name = column(b, key.local, m)
    if not name or not b.v[key.local]["ref"]:
        return False
    cue = m.words[0].partition(", ")[0] + ", "
    long = f"{cue}{name}’s current reference is last used directly here."
    short = f"{cue}last direct use of {name}’s current reference."
    if (sentence not in (long, short) or not m.words[0].startswith(long)
            or not m.words[1].startswith(short)):
        return False
    witness = only(i for i in b.kind["ReferenceLastUse"]
                   if b.events[i]["place"] == dict(local=key.local, projection=[])
                   and related_input(b, i) and on_site(b, i, m)
                   and either_test(b, i, m, cue))
    return witness is not None
