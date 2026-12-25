"""Which of the new geometry reports are old references?

Use the previous drawing's reason for the missing stroke. Start at its
MIR location in the new independent dump and check every reachable use
up to the next store to the local. Record the stops, including both
arms for a replaced value. Never test a rendered sentence as evidence.
"""

from pathlib import Path
from collections import Counter, defaultdict
import json, gzip, sys


def gaps(root):
    return {
        (q["program"], q["mark"]): q
        for q in map(json.loads, (root / "reader2-findings.jsonl").open())
        if q["rule"] == "geom_timeline_gap"
    }


def load(root, name):
    return json.load(gzip.open(root / "pages" / (name + ".json.gz")))["checks"]


def old(d, label, r):
    m = d["marks"]
    for id, i in m["elements"]:
        z = m["list"][i]
        if id.split("@L")[0] != label or not z["state"] or not z["rows"]:
            continue
        lo, hi = z["rows"]
        number = lambda n: d["rows"].get(str(n), n)
        if not number(lo) <= r < number(hi):
            continue
        for body, p in z["reason"]["parts"]:
            for cause in p["causes"]:
                if "Line" in cause["fact"]:
                    w = next(w for w in d["witnesses"] if w["body"] == body)
                    yield (
                        body,
                        cause["fact"]["Line"][0],
                        w["locations"][cause["at"]],
                        z["on"]["Column"]["places"],
                    )


def proof(raw, at, place):
    local = place["local"]
    visits = set()
    todo = [tuple(at)]
    stops = []
    reads = []
    events = defaultdict(list)
    for ev in raw["events"]:
        if (ev.get("place") or {}).get("local") == local:
            events[tuple(ev["at"])].append(ev)
    while todo:
        point = todo.pop()
        if point in visits:
            continue
        visits.add(point)
        stop = False
        for ev in events[point]:
            k = ev["k"]
            p = ev["place"]["projection"]
            if k in ("Assignment", "ScopeEnd", "CallResult") and not p:
                stops.append([point, k])
                stop = True
            if k == "DropSite":
                stops.append([point, k, ev["drop_live"], ev["drop_origins"]])
                if ev["drop_live"] and ev["drop_origins"]:
                    reads.append([point, k, p])
                stop = True
            if k in ("Borrow", "Copy", "Move", "Read", "Address", "Inspect") or (
                k == "Assignment" and "deref" in p
            ):
                reads.append([point, k, p])
        if stop:
            continue
        b, i = point
        block = raw["blocks"][b]
        if i < block["end"][1]:
            todo.append((b, i + 1))
        else:
            todo.extend(map(tuple, block["checked_targets"]))
    return dict(at=at, place=place, steps=len(visits), stops=stops, reads=reads)


def compare(before, after, dest):
    x, y = gaps(after), gaps(before)
    rows = []
    hist = Counter()
    for name, k in sorted(x.keys() - y.keys()):
        q = x[name, k]
        label = k[5 : k.rindex("@L")]
        previous = load(before, name)
        current = load(after, name)
        blocks = {r["body"]: r for r in current["rustc"]}
        for old_body in previous["rustc"]:
            newer = blocks[old_body["body"]]
            for field in ("name", "blocks", "events", "vars"):
                assert old_body[field] == newer[field], (name, field)
        for r in json.loads(q["why"].split("row(s) ")[-1].rstrip(".")):
            checks = []
            for b, s, at, places in old(previous, label, r):
                w = next(w for w in current["witnesses"] if w["body"] == b)
                idle = {e for v, e, _ in w["gap_table"]["idle"] if v == s}
                cut = [
                    es
                    for lo, hi, _, es, _ in w["cuts"]
                    if es
                    and any(
                        current["rows"].get(str(i)) == r + 1 for i in range(lo, hi + 1)
                    )
                ]
                used = any(set(es) <= idle for es in cut)
                for place in places:
                    checks.append(
                        dict(body=b, slot=s, cut=used, **proof(blocks[b], at, place))
                    )
            category = (
                "no old"
                if not checks
                else (
                    "read"
                    if any(c["reads"] for c in checks)
                    else (
                        "cut"
                        if all(c["cut"] for c in checks)
                        else "between expressions"
                    )
                )
            )
            hist[category] += 1
            row = dict(name=name, mark=k, row=r, evidence=checks)
            if category in ("no old", "read"):
                print(name, label, r, [(c["at"], c["reads"][:2]) for c in checks])
            rows.append(row)
    stats = dict(
        previous=len(y),
        current=len(x),
        added=len(x.keys() - y.keys()),
        removed=len(y.keys() - x.keys()),
        programs=len({e["name"] for e in rows}),
        rows=len(rows),
        evidence=hist,
    )
    (dest / "gap-changes.json").write_text(json.dumps(stats, indent=2) + "\n")
    (dest / "gap-changes.json.gz").write_bytes(
        gzip.compress(json.dumps(rows).encode(), mtime=0)
    )
    print(stats)
    assert rows and not hist["read"] and not hist["no old"]


if __name__ == "__main__":
    compare(*map(Path, sys.argv[1:]))
