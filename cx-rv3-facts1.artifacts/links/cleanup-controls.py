"""Withdraw the unwind receipt and preserve the normal destructor proof.

Run with TAG to check both paths in the Book, or with TAG OLD NEW to
also audit a pair of ledgers on exactly the same render.
"""
from collections import Counter
import gzip
import json
import sys

from observe_case import Body, base, only, pointer_targets, rb
from rv3_destruction import single_runtime
from evidence import citations, records


def book(tag):
    folder = base / tag
    d = rb.Drawing(folder, folder / "book/c9_06_panic_branch.rs.z")
    b = Body(d, d.bodies[3], list(pointer_targets(d)))
    b.prove()
    site, run = 68, 73
    unwind, cleanup = 70, 72
    assert b.events[site]["place"] == b.events[unwind]["place"]
    assert b.events[run]["place"] == b.events[cleanup]["place"]
    assert single_runtime(b, site) == run and b.reasons[site] and b.reasons[run]
    assert single_runtime(b, unwind) is None
    for i in (unwind, cleanup):
        assert b.rows[i]["rule"] == "C6" and not b.reasons[i]
    # The runtime event and its runtime graph block each need to
    # belong to ordinary execution. A common place cannot prove this.
    block = only(x for x in b.raw["runtime_graph"] if x["bb"] == b.events[run]["runtime"][0])
    for obj in (b.events[run], block):
        assert obj["cleanup"] is False
        obj["cleanup"] = True
        try:
            assert single_runtime(b, site) is None
        finally:
            obj["cleanup"] = False
    assert single_runtime(b, site) == run
    print("Book normal drop retained, cleanup pair withheld, 2 cleanup mutations rejected")


def transition(before, after):
    changed = set()
    retired = set()
    counts = Counter()
    total = preserved = 0
    with gzip.open(base / (after + "-evidence.jsonl.gz"), "wt") as out:
        for old, new in zip(records(before), records(after), strict=True):
            name = old["program"]
            suite = name.partition("/")[0] if name.startswith(("book/", "combos/")) else "corpus"
            assert name == new["program"] and old["compiler"] == new["compiler"]
            for a, b in zip(old["events"], new["events"], strict=True):
                total += 1
                if a["reason"] != b["reason"]:
                    assert a["result"] in ("C8", "C10") and b["result"] == "C6" and b["reason"] is None
                assert {**a, "result": b["result"], "links": b["links"], "reason": b["reason"]} == b
                if a["result"] == b["result"]:
                    assert list(citations(old, a)) == list(citations(new, b))
                    preserved += len(a["links"])
                    continue
                assert b["lane"] == "cleanup" and b["result"] == "C6" and not b["links"]
                key = name, str(b["body"]), str(b["index"])
                assert key not in changed
                changed.add(key)
                receipts = list(citations(old, a))
                if a["result"] == "stated":
                    assert a["k"] in ("DropSite", "RuntimeDrop") and receipts
                    assert all(c["reason"] == "destructor on cleanup from explicit panic" for c in receipts)
                    retired.add(name)
                else:
                    assert not receipts
                counts[suite, a["result"], a["k"]] += 1
                row = dict(suite=suite, program=name, compiler=new["compiler"], event=b,
                           before=a["result"], prior_detail=a["reason"], withdrawn=receipts)
                print(json.dumps(row, ensure_ascii=False, separators=(",", ":")), file=out)
    keys = [tuple(line.split("\t")[3:6]) for line in (base / (after + "-keys.tsv")).read_text().splitlines()]
    assert changed == set(keys) and len(changed) == len(keys) and retired
    print(before, "→", after, total, "events", preserved, "unchanged citations across event links")
    print(len(changed), "status changes to C6, unwind receipts removed in", len(retired), "programs")
    for key, n in sorted(counts.items()):
        print(*key, "→ C6", n)


if __name__ == "__main__":
    book(sys.argv[1])
    if len(sys.argv) > 2:
        transition(*sys.argv[2:])
