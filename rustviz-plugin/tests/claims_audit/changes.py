"""changes.py WORK OUTPUT. Compare the B1 and candidate contract panels and classify sidecar changes."""
from collections import Counter
import json
from pathlib import Path
import re
import sys
import zlib

work, out = map(Path, sys.argv[1:])
stats = Counter()
attrs = re.compile(r' data-rv-claim="([^"]*)"')
titles = re.compile(r'data-tooltip-text="([^"]*)"')


def records(rv):
    grouped = {}
    for r in rv["facts"]["text_claims"]["records"]:
        for c in r["claims"]:
            k = (r["panel"], r["ordinal"], r["clause"], c["template"], c["id"])
            grouped.setdefault(k, []).append((r["text"], r["range"], c["marks"], c["witness"], c["audit"]))
    return grouped


with (out / "changes.tsv").open("w") as ledger:
    print("fixture", "changed claim attributes vs B1", "changed record fields by template", sep="\t", file=ledger)
    for path in sorted((work / "base").rglob("*.z")):
        name = path.relative_to(work / "base")
        old, new = [json.loads(zlib.decompress(p.read_bytes())) for p in (path, work / "new" / name)]
        if "error" in old:
            assert old == new
            stats["unrendered pairs"] += 1
            continue
        stats["rendered"] += 1
        changed = []
        for k in ("code_panel", "timeline_panel"):
            a, b = old[k], new[k]
            assert attrs.sub("", a) == attrs.sub("", b), name
            if a != b:
                changed.append(k)
                stats[k] += 1
            ts = titles.findall(b)
            stats["titles"] += len(ts)
            stats["blank attributes"] += sum(not t.strip() for t in ts)
        left, right = records(old), records(new)
        reasons = set()
        for key in left.keys() | right.keys():
            if key not in left or key not in right or len(left[key]) != len(right[key]):
                reasons.add(key[3] + "/occurrence")
                continue
            for a, b in zip(left[key], right[key]):
                for i, field in enumerate(["text", "range", "marks", "witness", "audit"]):
                    if a[i] != b[i]:
                        reasons.add(key[3] + "/" + field)
        stats["with record differences"] += bool(reasons)
        print(name.with_suffix(".rs"), ",".join(changed) or "-", ",".join(sorted(reasons)) or "-", sep="\t", file=ledger)
print(stats)
