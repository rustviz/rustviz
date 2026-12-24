"""Account for every verdict that disappeared or appeared on returning a single value."""

import json, sys, csv
from pathlib import Path
from collections import Counter, defaultdict


def read(path):
    rows = defaultdict(Counter)
    with open(path / "truth-all.tsv") as f:
        header = f.readline().rstrip().split("\t")
        assert header[:3] == ["program", "mark", "verdict"]
        for line in f:
            k, line = line.split("\t", 1)
            rows[k][line.rstrip("\n")] += 1
    return rows


def run(src, dest, out):
    a, b = read(src), read(dest)
    results = json.load(open(out / "receipts.json"))
    changes = {p["name"]: p for p in results["programs"]}
    affected = {}
    counts = Counter()
    reasons = Counter()
    for prog in sorted(set(a) | set(b)):
        if a[prog] == b[prog]:
            continue
        details = changes[prog.replace("/", "__")]
        old = a[prog] - b[prog]
        new = b[prog] - a[prog]
        for k, rows in [("was", old), ("now", new)]:
            for row, n in rows.items():
                mark, verdict, kind, form, way, cause, words, reason = row.split(
                    "\t", 7
                )
                assert mark.startswith("return>caller@L") and (kind, form) == (
                    "move",
                    "callergets",
                ), (prog, row)
                counts[k + " " + verdict] += n
                if reason:
                    reasons[k + " " + reason] += n
        affected[prog] = {"before": old, "after": new, "groups": details["totals"]}
    print("judge on merged returns", len(affected), counts, reasons)
    (out / "return-verdicts.json").write_text(
        json.dumps(dict(counts=counts, reasons=reasons, programs=affected), indent=2)
        + "\n"
    )


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
