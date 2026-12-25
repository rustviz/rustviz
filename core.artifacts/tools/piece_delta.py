"""Count the same programs with and without joined strokes.

Use the full, recovered first run in both columns. Retain the per-mark
counts as well as the counts per case. A single case can have several
contradictory answers even after duplicate rows have been removed.
"""

from collections import Counter, defaultdict
import csv, json, os, sys
from pathlib import Path


def table(p):
    data = json.loads((p / "truth-all.json").read_text())
    summaries = defaultdict(Counter)
    programs = defaultdict(set)
    unread = Counter()
    totals = Counter()
    with (p / "truth-all.tsv").open() as f:
        for row in csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE):
            name, kind, verdict = row["program"], row["kind"], row["verdict"]
            totals[verdict] += 1
            for cat in ("all", kind):
                summaries[cat][verdict] += 1
                programs[cat, verdict].add(name)
            if kind == "unread":
                unread[row["reason"]] += 1
    result = {
        k: {v: [n, len(programs[k, v])] for v, n in c.items()}
        for k, c in summaries.items()
    }
    assert result.pop("all") == data["questions_programs"]
    assert result == data["groups"]
    return dict(
        raw=data["questions_programs"],
        groups=result,
        forms=data["forms"],
        unread=unread,
    )


def readers(p):
    out = {}
    for name in ["reader", "reader2"]:
        counts = Counter()
        progs = defaultdict(set)
        with (p / (name + "-findings.jsonl")).open() as f:
            for row in map(json.loads, f):
                for label in (row["rule"], "all"):
                    counts[label] += 1
                    progs[label].add(row["program"])
        out[name] = {k: [n, len(progs[k])] for k, n in counts.items()}
    return out


if __name__ == "__main__":
    base, restored, now, dest = map(Path, sys.argv[1:])
    sources = [
        json.loads((p / "sources.json").read_text()) for p in [base, restored, now]
    ]
    assert sources[0].keys() == sources[1].keys() == sources[2].keys()
    for name in sources[0]:
        assert len({Path(src[name]).read_bytes() for src in sources}) == 1
    before = table(restored)
    before.update(readers(base))
    after = table(now)
    after.update(readers(now))
    result = dict(
        same_sources=len(sources[0]),
        truth=[restored.name, now.name],
        readers=[base.name, now.name],
        before=before,
        after=after,
    )
    for value in (before, after):
        print(
            value["raw"],
            value["reader"]["all"],
            value["reader2"]["all"],
            value["unread"],
        )
    (dest / "piece-delta.json").write_text(
        json.dumps(result, sort_keys=True, indent=2) + "\n"
    )
