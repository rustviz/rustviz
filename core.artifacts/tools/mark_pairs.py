"""Compare every mark and the words and pieces a browser receives.

Run on two complete --checks snapshots of the same programs. Match by ID
first. A dot gains a new ID when an event is added, so also match *unique*
dots by body, row range and primary compiler place. Pair unlabelled source
tokens by their extent and primary place. Keep each differing
record, both old and new, including marks without any hover or ID.
"""
import gzip
import json
import os
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as ET


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def kind(mark):
    k = mark["kind"]
    return k if isinstance(k, str) else next(iter(k))


def address(mark):
    col = (mark["on"] or {}).get("Column") if isinstance(mark["on"], dict) else None
    if kind(mark) == "Dot" and col:
        return canonical([mark["body"], mark["rows"], col["places"][0]])


def index(page):
    marks = page["checks"]["marks"]
    used, records = set(), {}
    labels = defaultdict(list)
    for panel in ("timeline_panel", "code_panel"):
        for elt in ET.fromstring(page[panel]).iter():
            key = elt.get("data-rv-id")
            if key is not None:
                labels[key].append([elt.get(f"data-{k}") for k in
                                    ("rv-kind", "tooltip-text", "rv-details")])
    for key, i in marks["elements"]:
        assert key not in records and i not in used, (key, i)
        records[key] = [marks["list"][i], page["claims"].get(key), labels.pop(key, [])]
        used.add(i)
    assert page["claims"].keys() <= records.keys()
    # Source tokens have coordinates and may have no separate ID.
    other = Counter(canonical(m) for i, m in enumerate(marks["list"]) if i not in used)
    return records, other, dict(labels)


def compare(job):
    key, a, b, src, dest = job
    assert Path(src).read_bytes() == Path(dest).read_bytes(), key
    old, new = [json.load(gzip.open(d / "pages" / (key + ".json.gz"))) for d in (a, b)]
    before, after = old["checks"], new["checks"]
    sizes = [len(x["marks"]["list"]) for x in (before, after)]
    stats = Counter({"pages": 1, "before": sizes[0], "after": sizes[1]})
    differences = []
    if before["rustc"] != after["rustc"]:
        left = canonical(before["rustc"]).replace(src, "<input>")
        right = canonical(after["rustc"]).replace(dest, "<input>")
        stats["path only" if left == right else "changed rustc"] += 1
    for panel in ("timeline_panel", "code_panel", "height"):
        if old[panel] != new[panel]:
            stats["changed " + panel] += 1
    if before["marks"] == after["marks"] and old["claims"] == new["claims"] and not any(
            stats["changed " + p] for p in ("timeline_panel", "code_panel")):
        stats["identical"] = sizes[0]
        return key, stats, differences
    left, blank_old, leftover = index(old)
    right, blank_new, added = index(new)
    assert leftover == added, (key, "unknown ID")
    stats["identical"] += sum((blank_old & blank_new).values())
    tokens = defaultdict(lambda: [[], []])
    for aonly, side in [(blank_old - blank_new, 0), (blank_new - blank_old, 1)]:
        for raw in aonly.elements():
            m = json.loads(raw)
            col = m["on"].get("Column") if isinstance(m["on"], dict) else None
            if kind(m) == "CodeWord" and col:
                at = canonical([m["body"], m["kind"], m["rows"], col["places"][0]])
            else:
                at = raw
            tokens[at][side].append([m, None, []])
    for lhs, rhs in tokens.values():
        if len(lhs) == len(rhs) == 1:
            differences.append([None, lhs[0], None, rhs[0]])
        else:
            differences.extend([None, m, None, None] for m in lhs)
            differences.extend([None, None, None, m] for m in rhs)

    def check(l, r):
        x, y = left.pop(l, None), right.pop(r, None)
        if x == y and l == r:
            stats["identical"] += 1
        else:
            differences.append([l, x, r, y])

    for name in sorted(left.keys() & right.keys()):
        check(name, name)
    dots = defaultdict(lambda: [[], []])
    for k, items in enumerate((left, right)):
        for name, (mark, _, _) in items.items():
            pos = address(mark)
            if pos is not None:
                dots[pos][k].append(name)
    for x, y in dots.values():
        if len(x) == len(y) == 1:
            check(x[0], y[0])
    for name in sorted(left):
        check(name, None)
    for name in sorted(right):
        check(None, name)
    for l, x, r, y in differences:
        change = "added" if not x else "removed" if not y else "paired"
        stats[change] += 1
        stats[change + " " + kind((x or y)[0])] += 1
        if x and y:
            stats["renamed"] += int(l != r)
            for part in x[0].keys() | y[0].keys():
                if x[0].get(part) != y[0].get(part):
                    stats["paired " + part] += 1
            stats["paired claims"] += int(x[1] != y[1])
            stats["paired labels"] += int(x[2] != y[2])
    assert sizes[0] == stats["identical"] + stats["removed"] + stats["paired"]
    assert sizes[1] == stats["identical"] + stats["added"] + stats["paired"]
    return key, stats, differences


def run(a, b, out):
    files = [json.loads((d / "sources.json").read_text()) for d in (a, b)]
    assert files[0].keys() == files[1].keys()
    jobs = [(k, a, b, files[0][k], files[1][k]) for k in sorted(files[0])]
    total, pages = Counter(), Counter()
    with gzip.GzipFile(out / "mark-pairs.jsonl.gz", "wb", mtime=0) as f, \
            ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for key, counts, diffs in pool.map(compare, jobs, chunksize=5):
            total.update(counts)
            pages.update(k for k, v in counts.items() if v)
            if diffs:
                f.write((canonical([key, diffs]) + "\n").encode())
    result = {k: [total[k], pages[k]] for k in sorted(total)}
    (out / "mark-pairs.json").write_text(json.dumps(result, indent=1) + "\n")
    print(b.name, result, flush=True)
    assert jobs and not total["changed rustc"]


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
