"""Count the independent reader's output, preserving its script and findings."""

import json, gzip, sys, hashlib, os
from collections import Counter, defaultdict
from pathlib import Path

source, page, target = map(Path, sys.argv[1:4])
second = sys.argv[4:] == ["v2"]
prefix = "reader2" if second else "reader"
baseline = "written37" if second else "written33"
tools = Path(__file__).resolve().parents[1] / "reader-check"
if second:
    tools = tools / "v2"
detector = (tools / "reader_check.py").read_bytes()
assert detector == (source / "reader_check.py").read_bytes()
if "RV_READER_72" in os.environ:
    sys.path.insert(0, str(Path(__file__).parent))
    from reader_current import current

    active = Path(os.environ["RV_READER_72"])
    if second:
        active = active / "v2"
    assert (active / "reader_check.py").read_bytes() == current(detector)
    detector = current(detector)
rules = (tools / "rules.txt").read_text().splitlines()
assert len(rules) == len(set(rules)) == (49 if second else 37)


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
after = tally(page / (prefix + "-findings.jsonl"))
summary = (page / (prefix + "-summary.txt")).read_text().splitlines()[0]
print(page.name, summary, after)
report = [
    "# What the independent reader flagged",
    "",
    summary,
    "",
    f"Each cell gives findings / programs. A reader flag needs checking. The first column is the supplied {baseline} run.",
    "",
    f"| Rule | {baseline} | {page.name} | Change |",
    "|---|---:|---:|---:|",
]
for k in after:
    a, m = before[k]
    b, n = after[k]
    report.append(f"| {k} | {a}/{m} | {b}/{n} | {b-a:+d} |")
report.append("")
(page / (prefix + ".md")).write_text("\n".join(report))
root = dict(
    run=page.name,
    inputs=summary,
    script=hashlib.sha256(detector).hexdigest(),
    **{baseline: before},
    counts=after,
)
(page / (prefix + ".json")).write_text(json.dumps(root, indent=1) + "\n")
for name in ((prefix + ".md"), (prefix + ".json")):
    (target / name).write_bytes((page / name).read_bytes())
(target / (prefix + "-findings.jsonl.gz")).write_bytes(
    gzip.compress((page / (prefix + "-findings.jsonl")).read_bytes(), mtime=0)
)
