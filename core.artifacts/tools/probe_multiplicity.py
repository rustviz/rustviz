"""Count both occurrences and distinct bindings at the same inserted use.

python3 -IB probe_multiplicity.py PREVIOUS CURRENT OUT
answer_delta.py asks if a previously disputed use still has any conflict.
If one stroke is shared instead of two, each of the two old occurrences
can still have a match. Preserve that answer and count the copies too.
"""

from collections import defaultdict
from pathlib import Path
import json, sys


def probes(root):
    counts = json.loads((root / "exact.json").read_bytes())
    by = defaultdict(list)
    for event in map(json.loads, (root / "exact.jsonl").open()):
        kind, cause, prog, line, variable, op = event[:6]
        if kind not in ("state", "word") or cause in (
            "different body", "different declaration", "no HIR column",
            "unresolved name", "probe failed",
        ):
            continue
        key = kind, prog, event[8], line, variable, tuple(event[13]), op
        by[key].append(dict(cause=cause, answer=event[6], claim=event[7], rows=event[10]))
    for kind in ("state", "word"):
        keys = [key for key in by if key[0] == kind]
        assert counts["exact " + kind] == [
            sum(len(by[k]) for k in keys), len({k[1] for k in keys})
        ]
    return by


def report(a, b, kind):
    totals = defaultdict(int)
    changes = []
    for k in sorted(a.keys() | b.keys(), key=str):
        if k[0] != kind:
            continue
        old, new = len(a[k]), len(b[k])
        totals["old"] += old
        totals["new"] += new
        totals["old keys"] += old != 0
        totals["new keys"] += new != 0
        totals["paired"] += min(old, new)
        totals["additional"] += max(0, new - old)
        totals["fewer"] += max(0, old - new)
        totals["new keys only"] += old == 0
        totals["old keys only"] += new == 0
        if old != new:
            changes.append(dict(key=k, before=a[k], after=b[k]))
    assert totals["old"] - totals["fewer"] + totals["additional"] == totals["new"]
    print(kind, dict(totals))
    return dict(counts=totals, changes=changes)


if __name__ == "__main__":
    prior, current, dest = map(Path, sys.argv[1:])
    a, b = probes(prior), probes(current)
    results = {k: report(a, b, k) for k in ("state", "word")}
    results.update(before=prior.name, after=current.name)
    (dest / "probe-counts.json").write_text(json.dumps(results, indent=2) + "\n")
