"""Report gains and losses of highlights, with the actual ranges in the input."""

from collections import Counter
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import os, sys, json, gzip

before, after, dest = map(Path, sys.argv[1:4])


def links(d, k):
    j = json.load(gzip.open(d / "pages" / (k + ".json.gz")))
    marks = j["checks"]["marks"]["list"]
    counts = Counter()
    for m in marks:
        if isinstance(m["kind"], dict) and "CodeWord" in m["kind"]:
            w = m["kind"]["CodeWord"]
            counts[
                m["rows"][0],
                w["from"],
                w["to"],
                next(iter(m.get("on") or {}), "unlinked"),
            ] += 1
    return counts


def compare(k):
    src = Path(sources[k]).read_bytes().decode("utf-8-sig").split("\n")
    a, b = links(before, k), links(after, k)
    changes = []
    for op, d in [("lost", a - b), ("gained", b - a)]:
        for n, start, end, kind in d.elements():
            line = src[n - 1]
            changes.append(
                (
                    op,
                    kind,
                    line.encode()[start:end].decode(),
                    k,
                    n,
                    start,
                    end,
                    line.strip(),
                )
            )
    return a.total(), b.total(), changes


sources = json.load(open(after / "sources.json"))
same = sorted(sources.keys() & json.load(open(before / "sources.json")).keys())
if __name__ == "__main__":
    with ProcessPoolExecutor(int(os.environ.get("STEVEDORE_THREADS", 8))) as pool:
        counts = list(pool.map(compare, same, chunksize=8))
    out = [l for _, _, ls in counts for l in ls]
    total = {
        "compared": len(same),
        "before": sum(a for a, _, _ in counts),
        "after": sum(b for _, b, _ in counts),
        "changes": Counter(op + " " + kind for op, kind, *_ in out),
    }
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "code-changes.json").write_text(json.dumps(total, indent=2) + "\n")
    (dest / "code-changes.json.gz").write_bytes(
        gzip.compress(json.dumps(out, ensure_ascii=False).encode(), mtime=0)
    )
    print(total)
    for op in ("lost", "gained"):
        print(Counter(s for o, k, s, *_ in out if o == op).most_common(14))
