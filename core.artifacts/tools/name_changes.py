"""Compare structured data behind every changed mark in a naming edit.
Keep place identity, origin, paths, qualifiers, repeats, order, and pieces.
A printed sentence can stand for several claims (the 'also' list). Split
that list on both sides before comparing the underlying claims.
"""

from collections import Counter
from pathlib import Path
import sys, json, gzip


def without_spelling(value):
    if isinstance(value, list):
        return [without_spelling(v) for v in value]
    if isinstance(value, dict):
        place = value.get("place")
        projected = isinstance(place, dict) and any(
            "downcast" in x or "constant_index" in x
            for x in place.get("projection", [])
        )
        return {
            k: without_spelling(v)
            for k, v in value.items()
            if not (projected and k == "text")
        }
    return value


def unpack(claims):
    return [
        without_spelling({**{k: v for k, v in a.items() if k != "also"}, "claim": c})
        for a in claims or []
        for c in [a["claim"], *a.get("also", [])]
    ]


def spans(labels):
    return [
        [
            kind,
            (
                sorted(
                    set(
                        tuple(tuple(span) for span in group)
                        for group in json.loads(details)["pieces"]
                    )
                )
                if details
                else None
            ),
        ]
        for kind, title, details in labels
    ]


def compare(path):
    stats = Counter()
    failures = []
    for key, marks in map(json.loads, gzip.open(path / "mark-pairs.jsonl.gz")):
        for l, x, r, y in marks:
            stats["changed"] += 1
            if not x or not y or l != r:
                failures.append([key, l, r, "identity"])
                continue
            stats["claims represented"] += len(unpack(x[1]))
            difference = len(y[1] or []) - len(x[1] or [])
            if difference:
                stats["regrouped"] += 1
                stats["printed more" if difference > 0 else "printed fewer"] += abs(
                    difference
                )
            for k, f in enumerate([without_spelling, unpack, spans]):
                left, right = f(x[k]), f(y[k])
                if left != right:
                    if k == 1 and sorted(map(str, left)) == sorted(map(str, right)):
                        stats["order of represented claims changed"] += 1
                    failures.append(
                        [key, l, r, ["mark", "claim", "piece"][k], left, right]
                    )
    stats["differences beyond spelling"] = len(failures)
    (path / "name-changes.json").write_text(
        json.dumps(dict(stats=stats, examples=failures), indent=1) + "\n"
    )
    print(path, stats, flush=True)
    return not failures


if __name__ == "__main__":
    assert all([compare(d) for d in map(Path, sys.argv[1:])])
