"""Count the independent reader's output, preserving its script and findings."""

import json, gzip, sys, hashlib
from collections import Counter, defaultdict
from pathlib import Path

source, page, target = map(Path, sys.argv[1:4])
tools = Path(__file__).resolve().parents[1] / "reader-check"
detector = (tools / "reader_check.py").read_bytes()
assert detector == (source / "reader_check.py").read_bytes()
rules = (tools / "rules.txt").read_text().splitlines()
assert len(rules) == len(set(rules)) == 37


def tally(p):
    counts = Counter()
    files = defaultdict(set)
    for f in map(json.loads, p.open()):
        r = f["rule"]
        counts[r] += 1
        files[r].add(f["program"])
        files[None].add(f["program"])
    assert not counts.keys() - set(rules)
    return {
        "total": [counts.total(), len(files[None])],
        **{r: [counts[r], len(files[r])] for r in rules},
    }


before = tally(source / "findings.jsonl")
after = tally(page / "reader-findings.jsonl")
summary = (page / "reader-summary.txt").read_text().splitlines()[0]
print(page.name, summary, after)
report = [
    "# What the independent reader flagged",
    "",
    summary,
    "",
    "Each cell gives findings / programs. A reader flag needs checking. The first column is the supplied written33 run.",
    "",
    f"| Rule | written33 | {page.name} | Change |",
    "|---|---:|---:|---:|",
]
for k in after:
    a, m = before[k]
    b, n = after[k]
    report.append(f"| {k} | {a}/{m} | {b}/{n} | {b-a:+d} |")
report.append("")
(page / "reader.md").write_text("\n".join(report))
root = dict(
    run=page.name,
    inputs=summary,
    script=hashlib.sha256(detector).hexdigest(),
    written33=before,
    counts=after,
)
(page / "reader.json").write_text(json.dumps(root, indent=1) + "\n")
for name in ("reader.md", "reader.json"):
    (target / name).write_bytes((page / name).read_bytes())
(target / "reader-findings.jsonl.gz").write_bytes(
    gzip.compress((page / "reader-findings.jsonl").read_bytes(), mtime=0)
)
