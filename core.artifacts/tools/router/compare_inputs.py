"""Compare two renders including inputs rustc declined. Preserve every objection."""

import gzip
import json
import os
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as xml

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from route_compare import compare, summarize


def labels(d, name):
    page = json.load(gzip.open(d / "pages" / (name + ".json.gz")))
    return Counter(
        (m.get("data-rv-kind"), m.get("data-rv-id"))
        for m in xml.fromstring(page["timeline_panel"]).iter()
        if m.get("data-rv-id")
    )


def one(args):
    row = compare(args)
    if row["errors"]:
        before, after, name = args
        a = labels(before, name)
        b = labels(after, name)
        row["missing"] = list((a - b).elements())
        row["added"] = list((b - a).elements())
    return row


def read(d):
    return {
        k: s
        for k, s, _ in map(json.loads, (d / "files.jsonl").read_text().splitlines())
    }


def run(before, after, output):
    a, b = (read(d) for d in (before, after))
    src, other = (json.loads((d / "sources.json").read_text()) for d in (before, after))
    assert src == other and src.keys() == a.keys() == b.keys()
    invalid = json.loads((before / "compiled.json").read_text())["diagnostics"]
    assert set(invalid) == {k for k in a if a[k] != "ok"}
    assert all(
        a[k] == b[k] == "compiler"
        and (before / "errors" / (k + ".txt")).read_bytes()
        == (after / "errors" / (k + ".txt")).read_bytes()
        for k in invalid
    )
    names = sorted(k for k in a if a[k] == b[k] == "ok")
    failed = sorted(k for k in a if a[k] != b[k])
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(one, [(before, after, k) for k in names], chunksize=8))
    changes = [r for r in rows if r["errors"]]
    missing = Counter(kind for r in changes for kind, mark in r["missing"])
    added = Counter(kind for r in changes for kind, mark in r["added"])
    summary = dict(
        total=len(a),
        valid=len(a) - len(invalid),
        refused=len(invalid),
        both=len(names),
        stopped=len(failed),
        changed_content=len(changes),
        missing=missing,
        added=added,
    )
    print(summary, flush=True)
    output.write_text(
        json.dumps(
            dict(summary=summary, failed=failed, changed=changes),
            indent=2,
            sort_keys=True,
        )
        + "\n"
    )
    good = [{k for k in results if results[k] == "ok"} for results in (a, b)]
    summarize(*good, rows, output.parent)
    assert not changes and not failed


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
