"""Store one release run and compare every result with the prior run.

Usage: python3 -IB outside_again.py PREVIOUS NEW TARGET
Read release-draw* and release-confirm* from RUNDIR. Keep attempts too.
"""

from collections import Counter
from pathlib import Path
import gzip, os, sys, json, re

here = Path(os.environ["RUNDIR"])
old, new = sys.argv[1:3]
out = Path(sys.argv[3])
out.mkdir(parents=True, exist_ok=True)


def read(version, label):
    folder = here / ("release-" + label + version)
    rows = (folder / "table.tsv").read_bytes().splitlines()
    triples = []
    for line in rows:
        cells = line.decode().split("\t")
        assert len(cells) >= 3
        triples.append(cells[:3])
    if version == new:
        data = "".join("\t".join(fields) + "\n" for fields in triples)
        (out / (label + ".tsv.gz")).write_bytes(gzip.compress(data.encode(), mtime=0))
        if label == "draw":
            summary = (folder / "summary.md").read_text()
            (out / "summary.md").write_text(
                "\n".join(x.rstrip() for x in summary.strip().splitlines()) + "\n"
            )
    status = {s: v for s, t, v in triples}
    return status, len(rows) - len(status)


a, _ = read(old, "draw")
b, again = read(new, "draw")
c, rechecks = read(new, "confirm")
expected = {k: v for k, v in b.items() if v not in ("ok", "rejected")}


def delta(a, b):
    return {
        k: [a.get(k), b.get(k)]
        for k in sorted(a.keys() | b.keys())
        if a.get(k) != b.get(k)
    }


rep = dict(
    previous=old,
    current=new,
    files=len(b),
    retries=again,
    totals=Counter(b.values()),
    changes=delta(a, b),
    repeat=Counter(c.values()),
    repeat_retries=rechecks,
    changes_on_repeat=delta(expected, c),
)
(out / "compare.json").write_text(json.dumps(rep, indent=2) + "\n")
print(rep)
assert a.keys() == b.keys() and c == expected
assert not rep["changes"]
