"""A withheld proof whose only rivals are already stated by other words.

rv3_placement.separate withholds two conclusions about the same kind of
operation that cite the same words, because nothing tells the reader
which operation each describes. That is right when neither operation is
explained elsewhere. Often one of the two is a sibling at a written
break, continue or return that another rule credits with its own
departure sentence; its first-match proof of the generic sentence is a
duplicate, and the generic sentence can only describe the other one.

Candidates are conclusions about open operations of the Opus kinds that
separate has already withheld (rv3_link_jumps runs it early, the item is
then in b.refused) or will withhold at the end of Body.prove. A
candidate is accepted again, unchanged, only when every rival item in
its bucket (same words in a style, a shared kind, different
operations) concerns operations that are all stated now by a conclusion
that separate keeps and that cites different words. The rival
operations go into via, which is the relation separate uses to allow
shared evidence. Nothing is credited if an operation in the candidate is
of another kind, if a rival operation is open, or if the candidate's
own operations are already stated.

The file name sorts last so the other rv3_link_o_* rules run first.
"""
from collections import defaultdict

MINE = frozenset(("LoanEnd", "Borrow", "DropSite", "RuntimeDrop", "ScopeEnd", "ReferenceLastUse"))
PREFIX = "indistinguishable uses of "


def words_of(refs, style):
    return frozenset((r[0], j) for r in refs for j in range(r[style][0], sum(r[style])))


def kinds(b, ix):
    by_kind = defaultdict(set)
    for i in ix:
        if not b.rows[i]["rule"]:
            by_kind[b.events[i]["k"]].add(i)
    return by_kind


def run(b):
    # Items: ("c", k) current conclusion, ("r", n) earlier refused item.
    items = {("c", k): (ix, refs, why, set(b.placements[k]["via"]))
             for k, (ix, refs, why) in enumerate(b.conclusions)}
    seen = set()
    for n, (ix, refs, why) in enumerate(b.refused):
        key = (tuple(ix), repr(refs), why)
        if why.startswith(PREFIX) and key not in seen:
            seen.add(key)
            items[("r", n)] = (ix, refs, why[len(PREFIX):], set())
    rivals = defaultdict(set)
    for style in (1, 2):
        buckets = defaultdict(list)
        for key, (ix, refs, _, via) in items.items():
            words = words_of(refs, style)
            for kind, rows in kinds(b, ix).items():
                for other, old, oldvia in buckets[words, kind]:
                    if old == rows or old <= via or rows <= oldvia:
                        continue
                    rivals[key].add(other)
                    rivals[other].add(key)
                buckets[words, kind].append((key, rows, via))
    withheld = {k for kind, k in rivals if kind == "c"}

    def surviving(i):
        return [k for k in b.reasons[i] if k not in withheld]

    done = set()
    for key in sorted(rivals):
        ix, refs, reason, via = items[key]
        live = [i for i in ix if not b.rows[i]["rule"]]
        if not live or any(b.events[i]["k"] not in MINE for i in live):
            continue
        if any(surviving(i) for i in live) or tuple(live) in done:
            continue
        mine = (words_of(refs, 1), words_of(refs, 2))
        extra = set()
        ok = True
        for other in rivals[key]:
            for i in items[other][0]:
                if b.rows[i]["rule"]:
                    continue
                kept = surviving(i)
                if not kept or i in live or any(
                        (words_of(b.conclusions[s][1], 1), words_of(b.conclusions[s][1], 2)) == mine
                        for s in kept):
                    ok = False
                    break
                extra.add(i)
            if not ok:
                break
        if ok and extra:
            done.add(tuple(live))
            rows = {}
            if key[0] == "c":
                # Rows the original rule verified separately keep their reason.
                rows = {b.by_target[r[0]].m.line: w["position"]
                        for r, w in zip(refs, b.placements[key[1]]["anchors"])
                        if w["position"] not in ("instruction", "related instruction")}
            b.record(list(ix), refs, reason + ", rival siblings stated separately",
                     via=sorted(via | extra), rows=rows)
