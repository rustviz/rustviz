"""Recount the saved mark comparisons and every geometric objection.

Usage: summary.py PATH main rare pairs combinations gen1 ...
PATH has one SET-before and SET-after directory per set. The compressed
rows need no Rust toolchain or raw pages. Never remove reported findings.
"""

from collections import Counter
import gzip
import json
from pathlib import Path
import sys


def read(root, name):
    return json.loads((root / (name + ".json")).read_text())


def rows(root, name):
    return json.loads(gzip.decompress((root / (name + ".json.gz")).read_bytes()))


def tally(root, doc):
    arrows = read(root, "arrows")
    paint = read(root, "paint")
    assert not arrows["misses"] and not paint["rejected"] and not rows(root, "paint")
    c = paint["counts"]
    assert c["pages"] == [len(doc)] * 2 and arrows["checked"] == len(doc)
    ink = {}
    for name, pair in c.items():
        if name.startswith("listed "):
            kind = name[7:]
            assert c["painted " + kind] == pair
            assert c["caught omitted " + kind] == [pair[1]] * 2
            ink[kind] = pair[0]
    assert sum(ink.values()) == sum(v["marks"] for v in doc.values())
    assert arrows["arrows"] == ink["arrow"]
    for part in ("head", "shaft", "group"):
        assert c["detected hidden arrow-" + part] == [c["listed arrow"][1]] * 2
    hits, pages, damage = Counter(), Counter(), Counter()
    found, regular, reverse = set(), set(), set()
    for row in rows(root, "arrows"):
        name = row["name"]
        assert name in doc
        for rule, what, index, caught in row["trials"]:
            assert caught, (name, rule, what, index)
            damage[what] += 1
        hits.update(k for k, *_ in row["issues"])
        pages.update({k for k, *_ in row["issues"]})
        for k, *_ in row["issues"]:
            found.add(name)
            (reverse if k == "arrow-backtracks" else regular).add(name)
    assert set(hits) <= arrows["totals"].keys()
    for rule, pair in arrows["totals"].items():
        assert [hits[rule], pages[rule]] == pair
    assert not hits["mark-omitted"]
    for what, result in arrows["trials"].items():
        assert result["missed"] == 0 and result["tried"] == damage[what]
    book = {n for n in doc if n.startswith("book__")}
    lengths = read(root, "lengths")["summary"]
    assert hits["arrow-along-line"] == lengths["findings"]
    return dict(
        ink=ink,
        changes_detected=damage.total(),
        removed_detected=sum(
            v[0] for k, v in c.items() if k.startswith("caught omitted ")
        ),
        hidden_detected=sum(
            v[0] for k, v in c.items() if k.startswith("detected hidden ")
        ),
        hops=arrows["hops"],
        findings=hits.total(),
        pages=len(found),
        reversals=hits["arrow-backtracks"],
        reversal_pages=len(reverse),
        other=hits.total() - hits["arrow-backtracks"],
        other_pages=len(regular),
        rules=arrows["totals"],
        book=len(book),
        book_with_findings=len(found & book),
        long=lengths["longer_than_14"],
        parallel_and_long=lengths["parallel_and_long"],
    )


def one(base, name):
    before, after = (base / (name + "-" + v) for v in ["before", "after"])
    d = read(after, "geometry")
    assert d["total"] == d["compared"] and not d["failed_to_draw"] and not d["errors"]
    data = {x["name"]: x for x in rows(after, "geometry")}
    assert len(data) == d["total"] and not any(x["errors"] for x in data.values())
    assert d["marks"] == d["entries"] == sum(x["marks"] for x in data.values())
    assert all(x["marks"] == x["labels"] for x in data.values())
    for k, side in (("old", "before"), ("new", "after")):
        assert d["height_" + side] == sum(x[k] for x in data.values())
    d["largest_increase"] = max((x["new"] - x["old"], k) for k, x in data.items())
    if (after / "compiled.json").exists():
        a, b = [read(folder, "compiled") for folder in (before, after)]
        assert a == b and a["drawn"] == len(data) and not a["failures"]
        failed = read(after, "comparison")
        assert not failed["failed"] and not failed["changed"]
        assert (
            failed["summary"]["both"] == d["total"]
            and failed["summary"]["refused"] == a["invalid"]
        )
    if (after / "repeat.json").exists():
        repeat = read(after, "repeat")
        assert d["total"] == repeat["total"] and not repeat["different"]
    d["before"], d["after"] = tally(before, data), tally(after, data)
    assert d["before"]["ink"] == d["after"]["ink"]
    return d


def total(parts):
    counts = Counter()
    for part in parts:
        counts.update({k: v for k, v in part.items() if type(v) == int})
    result = dict(counts)
    result["percent"] = round(
        100 * (counts["height_after"] / counts["height_before"] - 1), 5
    )
    result["changes"] = sum((Counter(p["changes"]) for p in parts), Counter())
    for key in ["before", "after"]:
        entries = [x[key] for x in parts]
        table = {}
        for q, x in entries[0].items():
            if type(x) == int:
                table[q] = sum(s[q] for s in entries)
        table["ink"] = sum((Counter(p["ink"]) for p in entries), Counter())
        table["rules"] = {
            k: [sum(p["rules"][k][i] for p in entries) for i in range(2)]
            for k in entries[0]["rules"]
        }
        result[key] = table
    return result


if __name__ == "__main__":
    root = Path(sys.argv[1])
    results = {k: one(root, k) for k in sys.argv[2:]}
    gen = [v for k, v in results.items() if k.startswith("gen")]
    if gen:
        results["generated"] = total(gen)
    print(json.dumps(results, ensure_ascii=False, indent=2, sort_keys=True))
