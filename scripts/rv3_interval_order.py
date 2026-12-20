"""Read the chronology of a single loan, independently of the SVG writer.

Use the normal MIR loan-end edge, the exact assignment and the two
separate statement offsets on an actual pointer target. Dot and icon
can be the same reading. Do not use V2 proof IDs or their ordering.
"""
from collections import Counter, defaultdict

from rv3_borrows import borrows, edge_matches, loan_key
from rv3_observe import Body, only, pointer_targets


def candidate(words):
    return any(" ends " in style and "borrow" in style.lower() for style in words)


def separate(b):
    by_key = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        if b.rows[n]["lane"] == "normal":
            by_key[loan_key(b.events[n])].append(n)
    counts = Counter()
    matches = []
    for i in b.kind["Borrow"]:
        e = b.events[i]
        if b.rows[i]["rule"] or b.rows[i]["lane"] != "normal":
            continue
        n = only(k for k in by_key[loan_key(e)] if edge_matches(b, i, k))
        if n is None:
            continue
        # Each half must have its own positive evidence with this
        # compiler occurrence, including callee and path. Take the
        # terminal citation for a receipt which also names the issue.
        def lines(index):
            return [b.conclusions[k][1][-1] for k in b.reasons[index]]
        left, right = only(lines(i)), only(lines(n))
        if not left or not right or left[0] != right[0] or left == right:
            continue
        t = b.by_target[left[0]]
        if t.m.role not in ("dot", "call"):
            continue
        # A method can be used twice at the same point on the screen.
        # Reusing an offset does not establish occurrence order.
        ids = []
        for pair in (left, right):
            for s in (0,1):
                start, length = pair[s+1]
                words = t.words[s]
                phrase = words[start:start+length]
                if not phrase or sum(words[k:k+length] == phrase for k in range(len(words))) != 1:
                    break
                ids.append((t.target,s,start,length))
        if len(ids) == 4:
            counts.update(ids)
            matches.append((i, n, t, left, right, ids))
    for i, n, t, left, right, ids in matches:
        if all(counts[key] == 1 for key in ids):
            yield i, n, t, left, right


def inspect(d):
    if not any(candidate(m.words) for m in d.marks if m.hit and m.role in ("dot", "call")):
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        if not any(e["k"] == "Borrow" for e in raw["events"]):
            continue
        b = Body(d, raw, targets)
        borrows(b)
        for i, n, t, left, right in separate(b):
            for s in (0, 1):
                a, length = left[s+1]
                z, _ = right[s+1]
                if a+length <= z:
                    d.stats["ordered borrow and release"] += 1
                    continue
                d.flag(t.m, "release before ordinary borrow", [
                    b.body, i, b.events[i]["at"], n, b.events[n]["at"], b.events[n]["successor"],
                    left, right], s)
