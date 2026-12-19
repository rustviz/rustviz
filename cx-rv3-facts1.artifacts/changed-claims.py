"""Compare receipts across rendered products, including additions of hover text.

Target numbers index the vector of filled tooltips. Use the actual identity,
binding and pointer coordinates when that vector changes. Keep both complete
records of every difference, including changes outside the cited clauses.
This is a change inventory and never grants or cancels a coverage credit.
"""
from collections import Counter
import json
import sys
from links.evidence import records, citations


def details(doc, event):
    for claim in citations(doc, event):
        ids = []
        surrounding = []
        for cite in claim["cites"]:
            n = cite.pop("target")
            ids.append(n)
            target = doc["targets"][str(n)]
            cite["symbols"] = target["symbols"]
            surrounding.append(target["text"])
        yield claim, ids, surrounding


counts = Counter()
for a, b in zip(records(sys.argv[1]), records(sys.argv[2]), strict=True):
    name = a["program"]
    assert name == b["program"] and a["compiler"] == b["compiler"]
    counts["figures"] += 1
    for old, new in zip(a["events"], b["events"], strict=True):
        assert {k: v for k, v in old.items() if k not in ("links", "result")} == {
            k: v for k, v in new.items() if k not in ("links", "result")}
        counts["events"] += 1
        if old["result"] != new["result"]:
            counts[old["result"] + " -> " + new["result"]] += 1
        if not old["links"]:
            continue
        counts["previous keys"] += 1
        remain = list(details(b, new))
        for c, ids, text in details(a, old):
            counts["previous links"] += 1
            match = next((d for d in remain if d[0] == c), None)
            key = dict(program=name, body=old["body"], index=old["index"])
            if match is None:
                counts["changed link"] += 1
                print(json.dumps(dict(**key, before=[c, ids, text], after=list(details(b, new))),
                                 ensure_ascii=False))
                continue
            remain.remove(match)
            counts["same link"] += 1
            if ids != match[1]:
                counts["renumbered"] += 1
            if text != match[2]:
                counts["surrounding text"] += 1
                print(json.dumps(dict(**key, claim=c, before=text, after=match[2]),
                                 ensure_ascii=False))
print(dict(counts), file=sys.stderr)
