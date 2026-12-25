"""Check the addition of previously unframed compiler bodies.

Compare *all* former mark IDs, including marks other than borders, and
all their reasons and words. Leave the separate test for an unchanged
multiset of reasons in closure_frames.py intact. Run that test before
enabling new frames. Run its body and geometry checks again on the new
set, with --verify-coroutines.
"""

import argparse
import gzip
import json
import os
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parent))
from closure_frames import inventory


def read(path):
    p = json.load(gzip.open(path))
    marks = inventory(p)
    labels = {}
    for node in ET.fromstring(p["timeline_panel"]).iter():
        if (mid := node.get("data-rv-id")) is None:
            continue
        if mid not in marks:
            continue
        item = (
            node.get("data-rv-kind"),
            node.get("data-tooltip-text"),
            node.get("data-rv-details"),
        )
        if mid in labels:
            assert labels[mid] == item, (mid, item, labels[mid])
        labels[mid] = item
    return p, marks, labels


def compare(pair):
    orig, new = pair
    counts = Counter(pages=1)
    key = new.name[:-8]
    records = []

    def record(test, *detail):
        counts[test] += 1
        records.append([key, test, *detail])

    old, a, left = read(orig)
    page, b, right = read(new)
    for part in ("rustc", "witnesses"):
        if old["checks"][part] != page["checks"][part]:
            record("error " + part)
    if old["code_panel"] != page["code_panel"]:
        record("error source")
    for k, m in a.items():
        counts["prior mark"] += 1
        if k not in b:
            record("error missing", k)
        elif b[k] != m:
            record("error reason", k)
        if old["claims"].get(k) != page["claims"].get(k):
            record("error claim", k)
        if left.get(k) != right.get(k):
            record("error caption", k)
    for k in sorted(b.keys() - a.keys()):
        m = b[k]
        if m["kind"] != "Frame" or k not in right:
            record("error other mark", k)
            continue
        body = m["body"]
        r = next(c for c in page["checks"]["rustc"] if c["body"] == body)
        if r["kind"] != "Closure" or not r["source"]["macros"]:
            record("error origin", k, r["source"])
        if any(body == h["body"] and h["kind"] == "Frame" for h in a.values()):
            record("error second frame", k, body)
        record("added frame", k, r["source"], m["reason"], page["claims"][k], right[k])
    return counts, records


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "out"):
        p.add_argument(name, type=Path)
    args = p.parse_args()

    def inputs(d):
        return json.loads((d / "sources.json").read_text())

    assert inputs(args.before) == inputs(args.after)
    files = sorted((args.after / "pages").glob("*.json.gz"))
    assert len(files) == len(inputs(args.after))
    pages, counts = Counter(), Counter()
    pairs = [(args.before / "pages" / f.name, f) for f in files]
    args.out.mkdir(exist_ok=True, parents=True)
    with gzip.GzipFile(
        args.out / "additions.jsonl.gz", "wb", mtime=0
    ) as f, ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for local, changes in pool.map(compare, pairs, chunksize=4):
            counts.update(local)
            pages.update(local.keys())
            for item in changes:
                f.write((json.dumps(item, ensure_ascii=False) + "\n").encode())
    result = {k: [v, pages[k]] for k, v in sorted(counts.items())}
    print(args.after.name, result, flush=True)
    (args.out / "additions.json").write_text(json.dumps(result, indent=2) + "\n")
    assert pairs and not any(k.startswith("error") for k in counts)


if __name__ == "__main__":
    main()
