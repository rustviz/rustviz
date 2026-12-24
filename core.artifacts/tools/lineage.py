"""Compare production and test file contents against a named starting tree.

From the repository root:
  python3 -IB core.artifacts/tools/lineage.py bea25e46 DEST

The unit is one nonblank line, ignoring whitespace. Count a retained
line at its old path first. Then use only net *new* occurrences of the
same text elsewhere. Each can account for at most one moved line.
Attribution of repeated punctuation to a particular source file is
arbitrary, so include the matches as well as the per-file summaries.
No credit for new implementation work or semantic changes is implied.
"""

from collections import Counter, defaultdict
from pathlib import Path
import gzip, json, os, subprocess, sys

start, out = sys.argv[1:]
dest = Path(out)
dest.mkdir(parents=True, exist_ok=True)
paths = ["rustviz-plugin/" + d for d in ("src", "page/src", "words/src")]


def git(*args):
    return subprocess.check_output(["git", *args], text=True)


def bag(src):
    return Counter("".join(line.split()) for line in src.splitlines() if line.strip())


def display(p):
    return p.removeprefix("rustviz-plugin/")


old = {
    display(p): bag(git("show", start + ":" + p))
    for p in git("ls-tree", "-r", "--name-only", start, "--", *paths).splitlines()
    if p.endswith(".rs")
}
now = {
    display(str(p)): bag(p.read_text())
    for root in paths
    for p in Path(root).rglob("*.rs")
}
files = sorted(old.keys() | now.keys())
removed, added = {}, defaultdict(Counter)
same = Counter()
for p in files:
    a, b = old.get(p, Counter()), now.get(p, Counter())
    same[p] = (a & b).total()
    removed[p] = a - b
    for k, n in (b - a).items():
        added[k][p] = n
moved = defaultdict(Counter)
incoming = Counter()
for p in files:
    for k, n in removed[p].items():
        options = added[k]
        for target, amt in options.most_common():
            if n == 0:
                break
            use = min(n, amt)
            if use:
                moved[p][target] += use
                incoming[target] += use
                options[target] -= use
                n -= use
header = [
    "file",
    "before",
    "same path",
    "moved out",
    "removed or rewritten",
    "moved in",
    "added or rewritten",
    "after",
]
lines = ["\t".join(header)]
totals = Counter()
for p in files:
    a, b = old.get(p, Counter()).total(), now.get(p, Counter()).total()
    if a == same[p] == b:
        continue
    cols = [
        a,
        same[p],
        moved[p].total(),
        a - same[p] - moved[p].total(),
        incoming[p],
        b - same[p] - incoming[p],
        b,
    ]
    assert min(cols) >= 0, (p, cols)
    totals.update(dict(zip(header[1:], cols)))
    lines.append("\t".join([p] + list(map(str, cols))))
assert totals["moved out"] == totals["moved in"]
lines.append("\t".join(["changed files"] + [str(totals[h]) for h in header[1:]]))
(dest / "lineage.tsv").write_text("\n".join(lines) + "\n")
(dest / "lineage.json").write_text(
    json.dumps(
        dict(
            start=start,
            totals=totals,
            destinations={p: c for p, c in moved.items() if c},
        ),
        indent=2,
    )
    + "\n"
)
print(start, dict(totals))
