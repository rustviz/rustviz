"""Check that the grouped claims have acquired only IDs, never lost one."""

from concurrent.futures import ProcessPoolExecutor
from collections import Counter
from pathlib import Path
from xml.etree import ElementTree
import gzip
import os
import json
import sys

was, now, dest = map(Path, sys.argv[1:])


def pair(k):
    def page(p):
        return json.load(gzip.open(p / "pages" / (k + ".json.gz")))

    a, b = page(was), page(now)
    assert a["code_panel"] == b["code_panel"], k
    assert a["timeline_panel"] == b["timeline_panel"], k
    assert a["claims"].keys() == b["claims"].keys(), k
    c = Counter(
        panels=1,
        hovers=sum(
            bool(n.get("data-tooltip-text"))
            for n in ElementTree.fromstring(a["timeline_panel"]).iter()
        ),
    )
    for mid, v in a["claims"].items():
        w = b["claims"][mid]
        c["marks"] += 1
        if v == w:
            continue
        c["changed marks"] += 1
        assert len(v) == len(w)
        for before, after in zip(v, w):
            if before == after:
                continue
            x, y = [
                item["claim"]["BorrowEnds"].pop("loans") for item in (before, after)
            ]
            assert before == after and set(x) <= set(y), (k, mid, x, y)
            c["changed claims"] += 1
            c["added identities"] += len(set(y) - set(x))
            c["extra occurrences"] += len(y) - len(x)
    return c


if __name__ == "__main__":
    keys = sorted(json.load(open(now / "sources.json")))
    assert set(keys) == set(json.load(open(was / "sources.json")))
    total, files = Counter(), Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for c in pool.map(pair, keys, chunksize=8):
            total.update(c)
            files.update(c.keys())
    summary = {k: [n, files[k]] for k, n in total.items()}
    print(now.name, "grouped loans", summary)
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "delta-ids.json").write_text(json.dumps(summary, indent=2) + "\n")
