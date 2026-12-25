"""Compare a change in explanation order before and after drawing.

Run against pages.py --checks roots with the same fixtures. A group of
loans can be split across different expressions, so check loan numbers
and the subjects given for that group separately. The input for each
loan must also agree exactly, including all places, certainty and proof.
"""

import argparse
import gzip
import json
import os
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from translate import evidence


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def expanded(items):
    result = set()
    for s in evidence(items):
        c = s["claim"]
        if isinstance(c, dict) and "BorrowEnds" in c:
            end = dict(c["BorrowEnds"])
            subjects = end.pop("of")
            loans = end.pop("loans")
            for name in subjects:
                result.add(
                    encode(dict(s, claim=dict(BorrowEnds=dict(end, subject=name))))
                )
            for loan in loans:
                result.add(encode(dict(s, claim=dict(BorrowEnds=dict(end, loan=loan)))))
        else:
            result.add(encode(s))
    return result


def orders(items):
    starts, ends = {}, {}
    for i, item in enumerate(items):
        for s in evidence([item]):
            c = s["claim"]
            if not isinstance(c, dict):
                continue
            for kind in ("BorrowMade", "Reserved"):
                if kind in c and "loan" in c[kind]:
                    starts.setdefault(c[kind]["loan"], (i, kind))
            if "BorrowEnds" in c:
                for n in c["BorrowEnds"]["loans"]:
                    ends.setdefault(n, i)
    for n in starts.keys() & ends.keys():
        i, kind = starts[n]
        yield kind, n, i, ends[n]


def compare(pair):
    before, after = pair
    pages = [json.load(gzip.open(f)) for f in pair]
    key = after.name[:-8]
    counts = Counter(pages=1)
    changes = []

    def change(kind, *parts):
        changes.append([kind, key, *parts])
        counts[kind] += 1

    if pages[0]["checks"]["marks"] != pages[1]["checks"]["marks"]:
        change("changed evidence")
    if pages[0]["code_panel"] != pages[1]["code_panel"]:
        change("changed source panel")
    a, b = [p["claims"] for p in pages]
    for mark in sorted(a.keys() | b.keys()):
        counts["checked"] += 1
        if mark not in a or mark not in b:
            change("missing mark", mark)
            continue
        left, right = a[mark], b[mark]
        if left != right:
            if expanded(left) != expanded(right):
                label = "changed claim"
            elif Counter(map(encode, left)) == Counter(map(encode, right)):
                label = "reordered"
            else:
                label = "regrouped"
            change(label, mark, left, right)
        for side, items in (("before", left), ("after", right)):
            counts[side + " statements"] += len(items)
            for kind, n, start, end in orders(items):
                counts[side + " paired " + kind] += 1
                if end < start:
                    change(side + " reversed " + kind, mark, n, items)
    return counts, changes


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "out"):
        p.add_argument(name, type=Path)
    a = p.parse_args()
    files = sorted((a.after / "pages").glob("*.json.gz"))
    pairs = [(a.before / "pages" / f.name, f) for f in files]
    counts, programs = Counter(), Counter()
    a.out.mkdir(exist_ok=True, parents=True)
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"])
    ) as pool, gzip.GzipFile(a.out / "order.jsonl.gz", "wb", mtime=0) as f:
        for local, records in pool.map(compare, pairs, chunksize=4):
            counts.update(local)
            programs.update(local.keys())
            for row in records:
                f.write((encode(row) + "\n").encode())
    result = {k: [counts[k], programs[k]] for k in sorted(counts)}
    print(a.after.name, result)
    (a.out / "order.json").write_text(json.dumps(result, indent=2) + "\n")
    assert pairs and not any(
        k.startswith(("changed", "missing", "after reversed")) for k in counts
    )


if __name__ == "__main__":
    main()
