"""Count MIR addresses per item and check every name change against them.

First run with one --checks directory. Run again with the original and
modified directories after mark_pairs.py. Compare even the mark IDs, claims
and rendered captions after substituting *only* the proved spelling change.
"""
import gzip
import json
import os
import re
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path


def scan(f):
    doc = json.load(gzip.open(f))["checks"]
    count, items = Counter(), []
    for t in doc["rustc"]:
        vs = t["vars"]
        ds = defaultdict(list)
        for k, v in enumerate(vs):
            if v.get("static"):
                ds[v.get("item_body"), v["item_path"]].append(k)
        if ds:
            count["items"] += len(ds)
            count["addresses"] += sum(map(len, ds.values()))
            count["repeated"] += sum(len(a) > 1 for a in ds.values())
            items.append([f.name[:-8], t["body"], [[*k, v] for k, v in ds.items()]])
        for e in t["events"]:
            if e["k"] != "Borrow" or e.get("loan") is not None:
                continue
            p = e["place"]
            v = vs[p["local"]]
            proj = p["projection"]
            if v.get("static"):
                count["static " + e["kind"]] += 1
            elif v.get("immutable_ref") and proj and isinstance(proj[-1], dict) and "field" in proj[-1]:
                count["field " + e["kind"]] += 1
    return count, items


def inventory(root):
    total, pages, items = Counter(), Counter(), []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for nums, rec in pool.map(scan, sorted((root / "pages").glob("*.json.gz")), chunksize=8):
            total.update(nums)
            pages.update(k for k, v in nums.items() if v)
            items.extend(rec)
    report = dict(counts=total, pages=pages, bodies=items)
    (root / "static-items.json").write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    print(root.name, total, pages)


def spellings(v):
    if isinstance(v, list):
        for item in v:
            yield from spellings(item)
    if isinstance(v, dict):
        if "place" in v and "text" in v and isinstance(v["place"], dict):
            yield v["place"], v["text"]
        if "Column" in v and isinstance(v["Column"], dict):
            col = v["Column"]
            if "label" in col:
                for place in col["places"]:
                    yield place, col["label"]
        for item in v.values():
            yield from spellings(item)


def verify(before, after):
    raw = json.loads((before / "static-items.json").read_text())
    reports = dict(map(json.loads, gzip.open(after / "mark-pairs.jsonl.gz")))
    expected, changes = defaultdict(dict), []
    counts = Counter()
    for key, body, items in raw["bodies"]:
        page = json.load(gzip.open(after / "pages" / (key + ".json.gz")))
        ms = page["checks"]["marks"]["list"]
        t, = [t for t in page["checks"]["rustc"] if t["body"] == body]
        seen = set()
        for item, path, addresses in items:
            columns = [m["on"]["Column"] for m in ms if m["body"] == body and m["kind"] == "Header"
                       and any(p["local"] in addresses and p["projection"] == ["deref"]
                               for p in m["on"]["Column"]["places"])]
            if not columns:
                counts["no header"] += 1
                continue
            column, = columns
            label = column["label"]
            assert label not in seen, (key, body, label)
            seen.add(label)
            for i in addresses:
                v = t["vars"][i]
                assert v["static"] and (item, path) == (v.get("item_body"), v["item_path"])
                assert any(p == {"local": i, "projection": ["deref"]} for p in column["places"])
                expected[key, body][i] = (label, len(addresses))
            counts["item headers"] += 1
            counts["addresses on headers"] += len(addresses)

    for key, diffs in reports.items():
        old, new = Counter(), Counter()
        renames = defaultdict(dict)
        for left, a, right, b in diffs:
            for rec, side in [(a, "before"), (b, "after")]:
                if not rec:
                    continue
                body = rec[0]["body"]
                roots = expected[key, body]
                for p, name in spellings(rec[:2]):
                    if p["local"] not in roots or not p["projection"]:
                        continue
                    target, size = roots[p["local"]]
                    base = name.partition(".")[0]
                    if base != target:
                        assert side == "before" and size > 1, (key, p, name, target)
                        assert re.fullmatch(re.escape(target) + r"[₀-₉]+", base), (key, name, target)
                        renames[body][base] = target
        for left, a, right, b in diffs:
            if a:
                text = json.dumps([left, a], sort_keys=True, ensure_ascii=False)
                for source, dest in renames[a[0]["body"]].items():
                    text = text.replace(source, dest)
                old[text] += 1
            if b:
                new[json.dumps([right, b], sort_keys=True, ensure_ascii=False)] += 1
        assert old == new, (key, str(old - new)[:250], str(new - old)[:250])
        counts["matched"] += old.total()
        counts["renamed IDs"] += sum(1 for a, x, b, y in diffs if x and not y and a)
        changes.append([key, old.total(), renames])
    result = dict(counts=counts, changes=changes)
    (after / "static-names.json").write_text(json.dumps(result, ensure_ascii=False, indent=1) + "\n")
    print(after.name, counts, [row[0] for row in changes])


if __name__ == "__main__":
    args = list(map(Path, sys.argv[1:]))
    (inventory if len(args) == 1 else verify)(*args)
