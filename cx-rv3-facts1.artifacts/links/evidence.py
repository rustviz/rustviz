"""Compare two frozen ledgers and keep exact receipts for every new credit.

From the checkout, python3 .../evidence.py BEFORE AFTER. Logs and
compressed rows go to RUNDIR/big. The program, body and inventory
index are all necessary to identify an occurrence.
"""
from collections import Counter
import gzip
import json
import os
from pathlib import Path
import sys

root = Path(os.environ["RUNDIR"]) / "big"


def records(tag):
    with gzip.open(root / (tag + ".ledger.gz")) as source:
        for line in source:
            yield json.loads(line)


def citations(doc, event):
    for key in event["links"]:
        item = doc["claims"][key]
        assert item["body"] == event["body"] and event["index"] in item["indices"]
        cites = []
        for cite in item["cites"]:
            t = doc["targets"][str(cite["target"])]
            assert t["hit"] and t["at"]
            quotes = []
            for mode, seq in zip(("explain", "brief"), t["sentences"], strict=True):
                start, width = cite[mode]
                assert 0 <= start < start + width <= len(seq)
                quotes.append(seq[start:start+width])
            cites.append({**cite, "quotes": quotes, **{k: t[k] for k in
                          ("id", "role", "hit", "column", "at", "lane", "binding")}})
        assert cites
        yield {**item, "cites": cites}


def compare(before, after):
    diff = Counter()
    keys = set()
    changed = set()
    programs = Counter()
    totals = Counter()
    original = 0
    old_links = 0
    with gzip.open(root / (after + "-evidence.jsonl.gz"), "wt") as out:
        for a, b in zip(records(before), records(after), strict=True):
            name = b["program"]
            suite = name.partition("/")[0] if name.startswith(("book/", "combos/")) else "corpus"
            programs[suite] += 1
            assert a["program"] == name and a["compiler"] == b["compiler"]
            for left, right in zip(a["events"], b["events"], strict=True):
                totals[suite] += 1
                assert {k: v for k, v in left.items() if k not in ("result", "links")} == {
                    k: v for k, v in right.items() if k not in ("result", "links")}
                # Status equality alone would allow an old proof to be
                # replaced by a weaker one. Keep the previous claim,
                # every operand, row, and exact pointer citation.
                if left["links"]:
                    original += 1
                    new = [b["claims"][key] for key in right["links"]]
                    for key in left["links"]:
                        previous = a["claims"][key]
                        assert previous in new, (name, key, previous)
                        for ref in previous["cites"]:
                            pos = str(ref["target"])
                            assert a["targets"][pos] == b["targets"][pos]
                        old_links += 1
                if left["result"] == right["result"]:
                    continue
                assert (left["result"], right["result"]) == ("missing", "stated")
                key = name, str(right["body"]), str(right["index"])
                assert key not in keys
                keys.add(key)
                changed.add(name)
                claims = list(citations(b, right))
                assert claims
                diff[suite, right["k"], tuple(sorted({c["reason"] for c in claims}))] += 1
                data = dict(suite=suite, program=name, compiler=b["compiler"], event=right,
                            before=left["result"], claims=claims)
                print(json.dumps(data, ensure_ascii=False, separators=(",", ":")), file=out)

    logged = [tuple(row.split("\t")[3:6]) for row in
              (root / (after + "-keys.tsv")).read_text().splitlines()]
    assert keys == set(logged) and len(keys) == len(logged)
    print(before, "→", after, dict(programs), dict(totals))
    print("preserved stated keys", original, "prior links", old_links)
    print("new stated keys", len(keys), "in", len(changed), "programs")
    for (suite, op, rules), count in sorted(diff.items()):
        print(suite, op, count, *rules, sep="\t")


if __name__ == "__main__":
    compare(*sys.argv[1:])
