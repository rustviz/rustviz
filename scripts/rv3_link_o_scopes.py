"""Sibling ends of storage on one row, each matched to its own sentence.

rustc can end the storage of one local at several points that the
drawing places on the same row: the fall-through exit of a block and an
early return, a ? residual or a break. rv3_scopes reads each end on its
own and takes the first sentence whose path prefix fits. "On this path"
fits every end, so two ends cite the same words and both are withheld.

Here all open ends of one local on one row form a group. Each end may
use only sentences whose prefix check_path accepts for that end and,
for a departure, for every return that reaches it. The prefix must be
present. The group is credited only when each style has exactly one
assignment of distinct sentences to the ends, on the same target for
both styles of one end. One conclusion cites every assigned sentence.
"""
from itertools import permutations
import re

from rv3_contact import anchors, lane as contact_lane, qualifier
from rv3_departures import routes
from rv3_observe import quote
from rv3_paths import written_row


def candidates(b, i, exit, natural):
    """(target, style, index) of each sentence that states this end."""
    e = b.events[i]
    l = e["place"]["local"]
    rt = routes(b.d, b.raw)
    found = set()
    for t, name in anchors(b, l):
        m = t.m
        if m.line != natural and not (exit and m.line == exit.line):
            continue
        if exit:
            if not rt.lane(m, exit.span):
                continue
        elif not contact_lane(b, i, m):
            continue
        subject = quote(name)
        explain = [subject + r" goes out of scope\.", "[Tt]he scope for " + subject + r" ends(?: here)?\."]
        brief = [subject + r" (?:leaves|goes out of) scope\.", "[Ee]nd of scope for " + subject + r"\."]
        if exit:
            for row, original in b.d.physical.items():
                if exit.line == original:
                    explain.append(subject + f" goes out of scope on return at L{row}" + r"\.")
                    brief.append(subject + f" leaves scope on return at L{row}" + r"\.")
        check = qualifier(b, i, exit, distinguish=True)
        for style, patterns in ((0, explain), (1, brief)):
            seq = t.words[style]
            for k, (_, body) in enumerate(seq):
                if any(re.fullmatch(rx, body) for rx in patterns) and check(m, seq, k, 1):
                    found.add((t.target, style, k))
    return found


def assign(group, options):
    """The unique injective choice per style, or None."""
    result = {}
    for style in (0, 1):
        pools = [sorted({(t, k) for t, s, k in options[i] if s == style}) for i in group]
        universe = sorted({x for p in pools for x in p})
        solutions = []
        for choice in permutations(universe, len(group)):
            if all(c in p for c, p in zip(choice, pools)):
                solutions.append(choice)
                if len(solutions) > 1:
                    return None
        if len(solutions) != 1:
            return None
        result[style] = solutions[0]
    picks = []
    for n, (x, y) in enumerate(zip(result[0], result[1])):
        if x[0] != y[0]:
            return None
        picks.append((x[0], [x[1], 1], [y[1], 1]))
    return picks


def conflicts(b):
    """The conclusions rv3_placement.separate will withhold (same test)."""
    from collections import defaultdict
    out = set()
    for style in (1, 2):
        buckets = defaultdict(list)
        for k, (ix, refs, _) in enumerate(b.conclusions):
            words = frozenset((r[0], j) for r in refs for j in range(r[style][0], sum(r[style])))
            by_kind = defaultdict(set)
            for i in ix:
                if not b.rows[i]["rule"]:
                    by_kind[b.events[i]["k"]].add(i)
            for kind, rows in by_kind.items():
                for other, old in buckets[words, kind]:
                    if (old == rows or old.issubset(b.placements[k]["via"])
                            or rows.issubset(b.placements[other]["via"])):
                        continue
                    out.update((other, k))
                buckets[words, kind].append((k, rows))
    return out


def credited(b, i, withheld):
    return any(k not in withheld for k in b.reasons[i])


def run(b):
    rt = routes(b.d, b.raw)
    withheld = conflicts(b)
    groups = {}
    for i in b.kind["ScopeEnd"]:
        q = b.events[i]["place"]
        if q["projection"] or b.site(i).get("ends_slot") != q["local"]:
            continue
        groups.setdefault((q["local"], written_row(b, i)), []).append(i)
    for (l, natural), group in groups.items():
        if len(group) < 2 or len(group) > 5:
            continue
        if any(b.rows[i]["rule"] or credited(b, i, withheld) for i in group):
            continue
        options = {}
        rows = {}
        for i in group:
            exits = sorted(rt.origins(b.events[i]["at"]), key=lambda x: x.write if x else ())
            if not exits:
                break
            common = None
            for k in exits:
                found = candidates(b, i, k, natural)
                common = found if common is None else common & found
                if k:
                    rows[k.line] = "return ending storage"
            if not common:
                break
            options[i] = common
        else:
            picks = assign(group, options)
            if picks:
                b.record(group, picks, "sibling storage ends, one sentence each", rows=rows)
