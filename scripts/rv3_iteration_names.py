"""Re-read which iterator ended before a binding left scope.

The binding, closing span, and selected edge are independent of the
product's sentence map. The same brace can have several real ends.
"""
from collections import defaultdict
import re

from rv3_inventory import loc
from rv3_observe import Body, pointer_targets
from rv3_paths import check_path, exhaustion_prefix, loop_result, nested_iterator, outcomes, written_row


def scope_exhaustions(b, m):
    paths = defaultdict(set)
    closes = set()
    for i in b.users[m.binding.local]:
        e = b.events[i]
        if e["k"] not in ("ScopeEnd", "DropSite") or e["place"]["projection"]:
            continue
        head = e["at"][0]
        if b.blocks[head]["cleanup"] or not b.blocks[head]["real"] or written_row(b,i) != m.line:
            continue
        iterations = [c for c in outcomes(b, head) if loop_result(b, c) is not None]
        for c in iterations:
            # In a sequence of loops the first one also had to finish.
            # Only the last iterator accounts for exiting this scope.
            if any(c != later and c in outcomes(b, later[2])
                   and later not in outcomes(b, c[2]) for later in iterations):
                continue
            if c[1] == "None" and (name := nested_iterator(b,c)):
                paths[exhaustion_prefix(b,c), name[1]].add(i)
                # A later decision can account for the scope end
                # itself, even if an iterator also necessarily ended.
                x, y = b.sites[loc(b.blocks[c[2]]["end"])]["callsite"]
                lo, hi = b.site(i)["span"]
                if (any(owner == b.owner and a <= m.binding.start < m.binding.stop <= x < y <= lo < hi == z
                        for a,z,_,_,owner,*_ in b.d.hir["cycle"])
                        and not any(c != later and c in outcomes(b, later[2])
                                    for later in outcomes(b, head))):
                    closes.add(i)
    return paths, closes


def inspect(d):
    # A switch appearing inside another loop is necessary for these
    # captions. Single loops do not require a header line reference.
    if len(d.hir["cycle"]) < 2:
        return
    targets = list(pointer_targets(d))
    bodies = {}
    for t in targets:
        m = t.m
        if (m.role != "dot" or not m.binding or m.line != m.end or m.lane
                or m.binding.body not in d.bodies
                or not any("scope" in s for s in m.words)):
            continue
        owner = m.binding.body
        if owner not in bodies:
            bodies[owner] = Body(d, d.bodies[owner], targets)
        b = bodies[owner]
        witness, closes = scope_exhaustions(b,m)
        if len(witness) != 1:
            continue
        (caption, iterator), ends = next(iter(witness.items()))
        for style, seq in enumerate(t.words):
            scope = (m.binding.name + " goes out of scope.", m.binding.name + " leaves scope.")
            unique = bool(ends & closes) and sum(text in scope for _,text in seq) == 1
            for prefix, text in seq:
                if text not in scope:
                    continue
                # The same dot may also cover a written break, a
                # separate path for which this name need not hold.
                if not unique and not re.search(r"\b(?:items|iterator|loop|another ends)\b", prefix):
                    continue
                d.stats["nested loop scope endings"] += 1
                if ((prefix != caption and iterator + " ends" not in prefix)
                        or not any(check_path(b,i,m,prefix) for i in ends)):
                    d.flag(m, "ambiguous iterator at scope end", [sorted(ends), caption, prefix], style)
