"""Match physical arrow ends to the transfer's own column and compiler point.

No coordinates come from the planner. A shaft starts at its own giving
dot. The tip is the second vertex of the arrowhead. Calls over dots may
leave 3 extra pixels of space at an incoming head.
"""

import argparse, gzip, json, math, os, re
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring

NUMBER = re.compile(r"[-+]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][-+]?[0-9]+)?")


def column(a):
    if isinstance(a, dict):
        return a.get("Column", {}).get("hash")


def points(a):
    p = {}
    for e in a.iter():
        typ = e.get("class")
        if typ == "arrow-head":
            a, b, c = p["head"] = list(
                zip(
                    *[iter(map(float, NUMBER.findall(e.get("points"))))] * 2,
                    strict=True,
                )
            )
            p["to"] = b
        elif typ == "arrow-shaft":
            p["from"] = tuple(
                map(float, NUMBER.findall(e.get("points", e.get("d")))[:2])
            )
    return p


def keys(m, side=None):
    for body, part in m["reason"]["parts"]:
        for z in part["causes"]:
            if side is None:
                yield body, z["at"], z.get("jump")
            else:
                tr = z["data"].get("Event", {}).get("what", {}).get("Transfer", {})
                for t in tr.values():
                    at = t[side]
                    if isinstance(at, dict):
                        at = at.get("at", at)
                        if isinstance(at, dict) and "Column" in at:
                            yield body, at["Column"][1], z.get("jump")


def correct_head(head):
    a, b, c = head
    base = tuple((l + r) / 2 for l, r in zip(a, c))
    return (
        abs(math.dist(base, b) - 12.75) < 0.02
        and abs(math.dist(a, c) - 12) < 0.02
        and abs(math.dist(a, b) - math.dist(b, c)) < 0.02
    )


def meets(side, pos, candidates, call):
    close = []
    for mid, xy, _ in candidates:
        gap = math.dist(pos, xy)
        if (
            abs(gap - (5.0 if call and side == "from" else 5.25)) < 0.02
            or side == "to"
            and abs(gap - 8.25) < 0.02
        ):
            close.append((mid, round(gap, 2)))
    return close


def scan(f):
    p = json.load(gzip.open(f))
    s = Counter()
    records = []
    c = p["checks"]["marks"]
    ms = {k: c["list"][i] for k, i in c["elements"]}
    dots = defaultdict(list)
    arrows = []
    for e in fromstring(p["timeline_panel"]).iter():
        mid = e.get("data-rv-id")
        if e.get("data-rv-kind") == "arrow":
            arrows.append(e)
        elif e.get("data-rv-kind") == "dot":
            x = next(v for v in e.iter() if "cx" in v.attrib)
            m = ms[mid]
            dots[column(m["on"])].append(
                (mid, (float(x.get("cx")), float(x.get("cy"))), set(keys(m)))
            )
    assert Counter(e.get("data-rv-id") for e in arrows) == Counter(
        mid for mid, m in ms.items() if m["kind"] == "Arrow"
    )
    for e in arrows:
        mid = e.get("data-rv-id")
        m = ms[mid]
        ends = points(e)
        a = column(m["on"])
        b = column(m.get("to"))
        pair = a is not None and b is not None
        category = (
            "self"
            if pair and a == b
            else "two" if pair else "none" if a is None and b is None else "one"
        )
        s[category] += 1
        rec = dict(id=mid, category=category)
        matches = {}
        problems = []
        call = isinstance(m.get("to"), dict) and "Function" in m["to"]
        head = ends["head"]
        if correct_head(head):
            s["sized"] += 1
            left, tip, right = head
            assert not correct_head([left, left, right])
            assert not correct_head([left, tip, left])
            s["rejected heads"] += 2
        else:
            s["wrong head"] += 1
            problems.append("head")
            rec["vertices"] = head

        for side, h in [("from", a), ("to", b)]:
            if h is None:
                continue
            pos = ends[side]
            want = set(keys(m, side))
            group = dots[h]
            choices = [d for d in group if d[2] & want]
            k = category + " " + side + " "
            s[k + ["unresolved", "unique", "several"][min(2, len(choices))]] += 1
            good = meets(side, pos, choices, call)
            s["dot ends"] += 1
            if len(good) != 1:
                problems.append(side)
                s["errors"] += 1
            else:
                [(matches[side], gap)] = good
                s["space " + str(gap)] += 1
                if len(choices) == 1:
                    for dx, dy in [(0, 30), (25, 0)]:
                        assert not meets(
                            side, (pos[0] + dx, pos[1] + dy), choices, call
                        )
                        s["rejected shifts"] += 1
                    for target in group:
                        if target[0] == matches[side]:
                            continue
                        wrong = (target[1][0] + 5.25, target[1][1])
                        if not meets(side, wrong, choices, call):
                            s["rejected wrong dot"] += 1
                        else:
                            s["wrong dot accepted"] += 1
                        break
            rec[side] = dict(
                point=pos,
                wanted=list(want),
                dots=[(id, xy, round(math.dist(pos, xy), 2)) for id, xy, _ in choices],
                matched=good,
            )
        if category == "self" and len(matches) == 2:
            s[
                "self same" if matches["from"] == matches["to"] else "self different"
            ] += 1
        if (
            problems
            or category == "self"
            or any(
                len(v.get("dots", [])) > 1 for v in rec.values() if isinstance(v, dict)
            )
        ):
            records.append(dict(rec, errors=problems))
    return f.name[:-8], s, records


def run(path):
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        paths = [
            path / "pages" / (key + ".json.gz")
            for key in sorted(json.load(open(path / "sources.json")))
        ]
        for key, s, r in pool.map(scan, paths, chunksize=5):
            stats.update(s)
            if r:
                cases[key] = r
    (path / "arrow-positions.json").write_text(
        json.dumps(dict(stats=dict(sorted(stats.items())), cases=cases), indent=1)
        + "\n"
    )
    print(path, len(paths), dict(sorted(stats.items())), len(cases), flush=True)
    return stats["errors"] + stats["wrong dot accepted"] + stats["wrong head"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directories", nargs="+", type=Path)
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} failures")
