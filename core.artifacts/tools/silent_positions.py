"""Match each pointer finding to its actual SVG, mark and compiler position.

Arguments are the pages.py output, drawing check's arrows.json.gz and output
JSON. The drawing reader must still report every unclickable stroke.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring
import gzip
import json
import os
import sys


def check(job):
    file, alerts = job
    with gzip.open(file) as f:
        page = json.load(f)
    marks = page["checks"]["marks"]
    ids = dict(marks["elements"])
    compiler = {w["body"]: w for w in page["checks"]["witnesses"]}
    counts = Counter()
    silent = set()
    kinds = {}
    for el in fromstring(page["timeline_panel"]).iter():
        k = el.get("data-rv-kind")
        mid = el.get("data-rv-id")
        if mid:
            kinds[mid] = k
        if k not in ("line", "branch_line"):
            continue
        m = marks["list"][ids[mid]]
        (body, why), = m["reason"]["parts"]
        w = compiler[body]
        inner = []
        for c in why["causes"]:
            st = c["data"]["State"]
            if isinstance(st, dict) and "Inside" in st:
                inner.append(c)
        if not inner:
            assert el.get("class") == "tooltip-trigger" and el.get("data-rv-details")
            assert page["claims"].get(mid), mid
            counts["interactive"] += 1
            continue
        assert inner == why["causes"]
        assert el.get("pointer-events") == "none", mid
        assert not el.get("class") and not el.get("data-tooltip-text")
        assert not el.get("data-rv-details") and not page["claims"].get(mid)
        assert not any("transparent" in c.get("style", "") for c in el)
        silent.add(mid)
        counts["silent " + k] += 1
        row, end = m["rows"]
        for c in inner:
            a, b = c["interval"]
            assert row == a and b > a and c["data"]["State"]["Inside"] == dict(above=a, below=b)
            assert not any(a < g <= b for g in w["gaps"]), (mid, a, b)
            assert not any(a < int(g) <= b for g in w["insertions"]), (mid, a, b)
            row = b
            _, cut = c["fact"]["Line"]
            tag, value = next(iter(cut.items()))
            if tag == "Before":
                point = value
            elif tag == "Along":
                point = w["edges"][value][1]
            else:
                assert tag == "Entering"
                gap, point = value
                assert any(w["edges"][e][1] == point for e in w["cuts"][gap][3])
            assert point == c["at"] and len(w["locations"][point]) == 2
            counts[tag] += 1
        assert row == end
    missed = Counter()
    blank = Counter()
    for rule, mark, msg in alerts:
        if rule == "pointer-misses":
            missed[mark] += 1
        if rule == "mark-without-text":
            blank[msg] += 1
            counts["silent text " + kinds[msg]] += 1
    assert Counter(silent) == missed, (file, list(missed.keys() ^ silent)[:4])
    assert set(blank).intersection(k for k, v in kinds.items() if v in ("line", "branch_line")) == silent
    return counts


def main(root, log, out):
    with gzip.open(log) as f:
        findings = {x["name"]: x["issues"] for x in json.load(f)}
    files = sorted((root / "pages").glob("*.json.gz"))
    assert len(files) == len(json.loads((root / "sources.json").read_text()))
    jobs = [(f, findings.get(f.name[:-8], [])) for f in files]
    counts = Counter(pages=len(jobs))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for row in pool.map(check, jobs, chunksize=4):
            counts.update(row)
    out.write_text(json.dumps(counts, indent=2) + "\n")
    print(counts)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
