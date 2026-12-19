"""A closing brace reached only when the conditional jump was skipped."""
import re

from rv3_inventory import loc
from rv3_link_jumps import decisions, normal, occurrences, record, route
from rv3_observe import READS, only
from rv3_paths import check_path, direct_outcome, fits, written_row


def alternatives(b, n, tests):
    """Cut all arrivals at the opposite edges of the jump tests.

    For A && B, the B test must itself be reached only through A.
    Require the two incoming paths !A and A && !B for the disjunction.
    """
    cuts = {}
    for _, value, k, to, _ in tests:
        edges = normal(b, k)
        other = only(t for t, pos in edges if t != to and not pos)
        if len(edges) != 2 or other is None:
            return
        case = direct_outcome(b, k, other)
        if not case or case[:2] != ("bool", not value):
            return
        cuts[k] = case
    todo = [b.events[n]["at"][0]]
    seen = set()
    reached = set()
    while todo:
        k = todo.pop()
        if k in seen or not k:
            return
        seen.add(k)
        before = b.pred.get((k, 0), ())
        if not before:
            return
        for prev, _ in before:
            if prev in cuts:
                if cuts[prev][3] != k:
                    return
                reached.add(prev)
            elif normal(b, prev) == [[k, 0]]:
                todo.append(prev)
            else:
                return
    if reached == cuts.keys():
        return list(cuts.values())


def fallthrough(b, n, sibling, candidates):
    end, other = b.events[n], b.events[sibling]
    if (end["place"] != other["place"] or b.site(n) != b.site(sibling)
            or b.rows[sibling]["rule"] or any(route(b, n, candidates))):
        return
    found = only(route(b, sibling, candidates))
    if not found:
        return
    jp, _, witness = found
    row = written_row(b, n)
    if row == jp[2]:
        return
    # The last normal edge returns to this very loop. In particular a
    # labelled break out of two loops has a different destination here.
    k = end["at"][0]
    back = only(normal(b, k))
    latch = b.sites[loc(b.blocks[k]["end"])]
    x, y = b.site(n)["span"]
    loop = only(r for r in b.d.hir["cycle"] if r[4] == b.owner
                and r[0] < jp[0] < jp[1] <= x < y == r[1] and r[:2] == tuple(latch["span"]))
    if (not loop or not back or back[1] or latch["macros"]
            or tuple(b.sites[loc(b.blocks[back[0]]["end"])]["span"]) != loop[:2]):
        return
    tests = decisions(b, sibling, jp)
    if not tests or not all(v[1] for v in tests):
        return
    cases = alternatives(b, n, tests)
    if not cases:
        return
    via = [sibling, witness]
    for _, _, split, _, _ in cases:
        block = b.blocks[split]
        tested = only(b.peers(block["end"], READS, block["tested"]))
        if tested is None:
            return
        via.append(tested)

    def accepts(m, cue):
        if m.lane or not cue:
            return False
        if len(cases) == 1:
            # The binding can be inside an earlier successful pattern.
            match = re.fullmatch(r"(?:When |On each pass where )(?:matching \w+ and )?(.+), ", cue)
            return match and fits(b, match[1], cases[0]) and check_path(b, n, m, cue)
        match = re.fullmatch(r"When (.+) or (.+), ", cue)
        return match and all(fits(b, term, case) for term, case in zip(match.groups(), cases, strict=True))

    part = only(occurrences(b, n, row, (x, y), accepts))
    if part:
        record(b, n, part, via, "after skipping a conditional jump")
