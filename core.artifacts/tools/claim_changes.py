"""Compare rendered claims before and after a change with a fixed set of inputs.

First account by exact mark and claim, then by claim without position or
condition. Keep the unpaired claims too. Multiplicities matter on a mark
that carries two events. These figures describe changes, not correctness.
"""

from concurrent.futures import ProcessPoolExecutor
from collections import Counter, defaultdict
from pathlib import Path
import os, sys, json, gzip

before, after = map(Path, sys.argv[1:3])
files = json.loads((after / "sources.json").read_bytes())
assert files == json.loads((before / "sources.json").read_bytes())


def claims(d, k):
    doc = json.load(gzip.open(d / "pages" / (k + ".json.gz")))
    return doc["claims"]


def key(c):
    return json.dumps(c, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def tag(c):
    return c if isinstance(c, str) else next(iter(c))


def different(k):
    old, new = (claims(d, k) for d in (before, after))
    if old == new:
        return k, []

    def rows(cs):
        def context(s):
            if s.get("may"):
                return (s["when"] + ", " if s.get("when") else "") + "may"
            return s.get("when")
        return Counter((key(s["claim"]), m, context(s)) for m, ss in cs.items() for s in ss)

    left, right = rows(old), rows(new)

    def index(items):
        out = defaultdict(list)
        for c, mid, w in items.elements():
            out[c].append((mid, w))
        return out

    a, b = index(left - right), index(right - left)
    result = []
    for s in sorted(set(a) | set(b)):
        claim = json.loads(s)
        changes = a[s]
        pending = []
        while changes:
            p = changes.pop()
            if t := next((t for t in b[s] if t[0] == p[0]), None):
                b[s].remove(t)
                result.append(
                    [
                        (
                            "qualified"
                            if not p[1]
                            else "condition lost" if not t[1] else "condition changed"
                        ),
                        p,
                        t,
                        claim,
                    ]
                )
            else:
                pending.append(p)
        while pending and b[s]:
            p = pending.pop()
            t = next((t for t in b[s] if p[1] == t[1]), b[s][-1])
            b[s].remove(t)
            result.append(["new mark" if p[1] == t[1] else "new mark and condition", p, t, claim])
        for p in pending:
            result.append(["claim out", p, None, claim])
        for t in b[s]:
            result.append(["claim in", None, t, claim])
    assert sum(map(len, old.values())) - sum(map(len, new.values())) == sum(
        (a is not None) - (b is not None) for _, a, b, _ in result
    )
    return k, result


def run():
    numbers = defaultdict(Counter)
    by_kind = defaultdict(Counter)
    output = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, changed in pool.map(different, sorted(files), chunksize=10):
            if not changed:
                continue
            for label, p, q, c in changed:
                numbers[label][k] += 1
                by_kind[label][tag(c)] += 1
            output[k] = changed

    def describe(c):
        return [c.total(), len(c)]

    totals = {k: describe(v) for k, v in numbers.items()}
    record = dict(
        previous=before.name,
        now=after.name,
        programs=len(files),
        changed=len(output),
        claims=totals,
        kinds=by_kind,
    )
    print("Programs with changed claims", len(output), "of", len(files), totals, flush=True)
    (after / "claim-changes.json").write_text(
        json.dumps(record, ensure_ascii=False, indent=2) + "\n"
    )
    (after / "claim-changes.json.gz").write_bytes(gzip.compress(key(output).encode(), mtime=0))


if __name__ == "__main__":
    run()
