"""Compare two complete runs on the same saved pages. Keep every rule."""
from collections import Counter
from pathlib import Path
import gzip
import json
import sys


def load(root):
    data = json.loads((root / "arrows.json").read_text())
    with gzip.open(root / "arrows.json.gz") as f:
        rows = json.load(f)
    issues = Counter()
    trials = {}
    for row in rows:
        name = row["name"]
        issues.update((name, *item) for item in row["issues"])
        for rule, problem, spot, caught in row["trials"]:
            trials[name, rule, problem, spot] = caught
    assert len(trials) == sum(d["tried"] for d in data["trials"].values())
    assert sum(not t for t in trials.values()) == len(data["misses"])
    assert sum(issues.values()) == sum(v[0] for v in data["totals"].values())
    assert data["inputs"] == data["checked"]
    return data, issues, trials


def run(before, after, dest):
    dest.mkdir(parents=True, exist_ok=True)
    files = {}
    changes = {}
    table = ["group\trule\tbefore\tpages\tafter\tpages\tremoved\tadded"]
    for suite in ("drawing", "routes"):
        for batch in ("main", "rare"):
            group = f"{batch}-{suite}"
            a, old, tried = load(before / group)
            b, new, repeated = load(after / group)
            for k in ("inputs", "checked", "arrows", "hops"):
                assert a[k] == b[k]
            assert a["totals"].keys() == b["totals"].keys()
            files[group] = {"before": a, "after": b}
            removed = old - new
            added = new - old
            for k, counts in a["totals"].items():
                diff = [sum(v for (_, r, *_), v in c.items() if r == k)
                        for c in (removed, added)]
                assert counts[0] - diff[0] + diff[1] == b["totals"][k][0]
                table.append("\t".join(map(str, (group, k, *counts, *b["totals"][k], *diff))))
            # The unrestricted changes used to be called pointer tests,
            # even where the last polyline was ink. They still run.
            labels = {
                "the pointer finds a line beside where it is": "the last polyline is displaced",
                "the pointer finds nothing": "the last polyline is lost",
            }
            for name, rule, problem, spot in tried:
                if problem in labels and labels[problem] not in a["trials"]:
                    assert repeated[name, rule, labels[problem], spot]
            assert a["trials"].keys() <= b["trials"].keys()
            gone = sorted(tried.keys() - repeated.keys())
            changes[group] = dict(
                removed=list(removed.elements()), added=list(added.elements()),
                before_only=gone, after_only=sorted(repeated.keys() - tried.keys())
            )
            print(group, "issues", old.total(), new.total(),
                  "negative controls", len(tried), len(repeated), "before only", len(gone))
            if gone:
                print(Counter((r, what) for _, r, what, _ in gone))
    (dest / "rules.tsv").write_text("\n".join(table) + "\n")
    (dest / "totals.json").write_text(json.dumps(files, indent=2) + "\n")
    (dest / "changes.json.gz").write_bytes(
        gzip.compress(json.dumps(changes, ensure_ascii=False).encode(), mtime=0)
    )


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
