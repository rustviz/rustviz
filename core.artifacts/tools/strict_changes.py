"""Compare all frozen verdicts, preserving duplicates and both sides of every change.
Show ID-only differences separately when the mark comparison pairs a dot.
"""
from collections import Counter
from pathlib import Path
import csv
import gzip
import json
import sys


def compare(before, after):
    pairs = {}
    with gzip.open(after / 'mark-pairs.jsonl.gz') as f:
        for line in f:
            key, marks = json.loads(line)
            for left, a, right, b in marks:
                if a and b and left != right:
                    assert (key, left) not in pairs
                    pairs[key, left] = right

    def verdicts(home, translate):
        with (home / 'truth-all.tsv').open() as f:
            rows = csv.reader(f, delimiter='\t', quoting=csv.QUOTE_NONE)
            header = next(rows)
            assert header[:3] == ["program", "mark", "verdict"]
            for key, mid, *answer in rows:
                assert len(answer) == len(header) - 2
                yield (key, translate.get((key.replace("/", "__"), mid), mid), *answer)

    earlier = Counter(verdicts(before, pairs))
    later = Counter(verdicts(after, {}))
    result = {"paired dot IDs": len(pairs), "identical after pairing": (earlier & later).total()}
    with gzip.GzipFile(after / "strict-changes.jsonl.gz", "wb", mtime=0) as f:
        for part, entries in [("before", earlier), ("after", later),
                              ("removed", earlier - later), ("added", later - earlier)]:
            why = Counter()
            for v in entries.elements():
                if part in ("added", "removed"):
                    f.write((json.dumps([part, *v], ensure_ascii=False) + "\n").encode())
                    why["/".join([v[2], v[3], v[4], v[6]])] += 1
                else:
                    why[v[2]] += 1
            result[part] = dict(sorted(why.items()))
    for k in ("removed", "added"):
        assert sum(result[k].values()) + result["identical after pairing"] == sum(
            result["before" if k == "removed" else "after"].values())
    (after / "strict-changes.json").write_text(json.dumps(result, indent=1) + "\n")
    print(after.name, result)


if __name__ == "__main__":
    compare(*map(Path, sys.argv[1:]))
