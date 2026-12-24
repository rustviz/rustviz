"""Compare each independent dot, instruction and operand route, including multiplicity.

Usage: arrow_visits.py BEFORE AFTER OUTPUT_STEM
BEFORE has one via chain per arrow. AFTER keeps one per cause. Loan
returns in BEFORE could already coincide. They have empty via chains.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip
import json
import os
import sys


def key(x):
    return json.dumps(x, sort_keys=True, separators=(",", ":"))


def counts(body, per_cause):
    evidence = Counter()
    for a in body["arrows"]:
        reasons = a["mark"]["causes"]
        assert reasons and reasons[0]["at"] == a["at"]
        if per_cause:
            routes = a["via"]
        else:
            if len(reasons) > 1:
                assert not a["via"] and "Back" in a["what"]
            routes = [a["via"]] * len(reasons)
        assert len(routes) == len(reasons)
        for reason, route in zip(reasons, routes):
            evidence[key([a["from"], a["to"], a["what"], reason, route])] += 1
    return evidence


def group(a):
    reasons = a["mark"]["causes"]
    if len(reasons) == 1 or "Back" in a["what"]:
        return
    assert "Dot" in a["from"] and "Dot" in a["to"]
    names = set()
    for r in reasons:
        ev = r["data"]["Event"]
        g = ev["what"]["Transfer"]["Give"]
        assert a["what"] == g["method"]
        names.add(
            key(
                [
                    g["from"]["value"],
                    g["to"]["value"],
                    g["method"],
                    ev["may"],
                    ev["when"],
                    r["arms"],
                    r["row"],
                    r.get("jump"),
                    r["way"],
                ]
            )
        )
    assert len(names) == 1
    return [a["from"], a["to"], json.loads(names.pop()), [r["fact"] for r in reasons]]


def compare(name):
    first, second = [json.load(open(d / name))["bodies"] for d in roots]
    assert len(first) == len(second)
    c = Counter(programs=1)
    groups = []
    for before, after in zip(first, second):
        assert before["name"] == after["name"]
        old = counts(before, False)
        new = counts(after, True)
        assert old == new, (
            name,
            before["name"],
            len(old - new),
            len(new - old),
            next(iter(old - new), None),
        )
        c["before"] += len(before["arrows"])
        c["after"] += len(after["arrows"])
        c["evidence"] += new.total()
        for a in after["arrows"]:
            if x := group(a):
                groups.append([before["name"], x])
                c["grouped"] += 1
                c["retained in groups"] += len(x[-1])
    assert c["before"] - c["after"] == c["retained in groups"] - c["grouped"]
    return name, c, groups


roots = [Path(x) / "tables" for x in sys.argv[1:3]]

if __name__ == "__main__":
    stem = Path(sys.argv[3])
    files = [{str(p.relative_to(root)) for p in root.rglob("*.json")} for root in roots]
    assert files[0] and files[0] <= files[1]
    total = Counter()
    merged = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, c, g in pool.map(compare, sorted(files[0]), chunksize=12):
            total.update(c)
            if g:
                merged[name] = g
    total["affected programs"] = len(merged)
    total["additional programs"] = len(files[1] - files[0])
    stem.with_suffix(".json").write_text(json.dumps(total, indent=2) + "\n")
    stem.with_suffix(".json.gz").write_bytes(
        gzip.compress(json.dumps(merged).encode(), mtime=0)
    )
    print(stem.name, dict(total), flush=True)
