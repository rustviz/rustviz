"""What receives the value returned by each displayed call?

Start from the raw call-result local, not a noun in the caption. Follow
reads of the unnamed result to an aggregate construction. Where a
route crosses more than one MIR statement use the published input
sequence, checking the reads and writes against the MIR sites.
Nameable fields are separate from a component sent to a whole-value mark.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, sys, os


def analyze(path):
    page = json.load(gzip.open(path))
    c = page["checks"]
    stats = Counter()
    cases = []
    ws = {w["body"]: w for w in c["witnesses"]}
    bodies = {b["body"]: b for b in c["rustc"]}
    arrows = defaultdict(list)
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        if m["kind"] != "Arrow":
            continue
        for b, part in m["reason"]["parts"]:
            for z in part["causes"]:
                r = (
                    z["data"]
                    .get("Event", {})
                    .get("what", {})
                    .get("Transfer", {})
                    .get("Result")
                )
                if r and type(r["from"]) == dict and "Call" in r["from"]:
                    arrows[b].append((mid, z, r))
    for body, events in arrows.items():
        w, b = ws[body], bodies[body]
        loc = {tuple(at): n for n, at in enumerate(w["locations"])}
        written = {}
        uses = defaultdict(list)
        paths = defaultdict(list)
        reads = defaultdict(list)
        for route in w["routes"]:
            paths[route[0]].append(route)
        for e in b["events"]:
            n = loc.get(tuple(e["at"]))
            if n is None or not e.get("place"):
                continue
            if e["k"] in ["Assignment", "CallResult"]:
                written[n] = e
            if e["k"] in ("Copy", "Move", "Borrow"):
                reads[n].append(e["place"])
            if (e["k"] in ["Copy", "Move"] and not e["place"]["projection"]) or (
                e["k"] == "Borrow" and e["place"]["projection"] == ["deref"]
            ):
                uses[e["place"]["local"]].append(n)
        for mid, z, r in events:
            n = r["from"]["Call"]
            method = r["method"]
            stats[method + " arrows"] += 1
            initial = written.get(n)
            if not initial or initial["k"] != "CallResult":
                stats["no raw result"] += 1
                continue
            if initial["place"]["projection"]:
                stats["direct projected destination"] += 1
                continue
            v = initial["place"]["local"]
            record = b["vars"][v]
            if record["copy_type"] != (method == "Copy"):
                stats["method differs"] += 1
            if v == 0 or record.get("names") or record["user"]:
                stats["named result or direct return"] += 1
                continue
            dest = r["to"]["at"]
            endpoint = (
                dest["Column"][1] if type(dest) == dict and "Column" in dest else None
            )
            candidates = []
            for first in uses[v]:
                for via in paths[first] or [[first]]:
                    aggs = [
                        (at, written[at]["aggregate"])
                        for at in via
                        if written.get(at, {}).get("aggregate")
                    ]
                    if not aggs:
                        continue
                    if endpoint is not None and endpoint != via[-1]:
                        continue
                    if not all(
                        any(
                            p["local"] == written[a]["place"]["local"] for p in reads[z]
                        )
                        for a, z in zip(via, via[1:])
                        if a in written
                    ):
                        stats["disconnected sequence"] += 1
                        continue
                    candidates.append((via, aggs))
            if not candidates:
                stats["no aggregate route"] += 1
                continue
            val = r["to"]["value"]
            what = val.get("Into", {}).get("what", {})
            place = what.get("place")
            if place and place["projection"]:
                stats["named projection"] += 1
                continue
            via, aggs = candidates[0]
            # In let (x,y)=(f(),g()) the last use of the aggregate
            # extracts the field. This arrow goes straight to x or y.
            last = aggs[-1][0]
            container = written[last]["place"]
            if last != via[-1] and any(
                p["local"] == container["local"]
                and len(p["projection"]) > len(container["projection"])
                for p in reads[via[via.index(last) + 1]]
            ):
                stats["extracted after construction"] += 1
                continue
            at, agg = aggs[-1]
            name = agg.get("adt") or agg.get("kind")
            stats[method + " component"] += 1
            stats[method + " " + str(name)] += 1
            printed = val.get("Into", {}).get("supply")
            p = (
                next(iter(printed))
                if type(printed) == dict
                else printed or next(iter(val))
            )
            stats["observed " + method + " " + str(p)] += 1
            cases.append(
                dict(
                    mid=mid,
                    body=body,
                    at=n,
                    via=via,
                    aggregate=at,
                    destination=dest,
                    group=name,
                    source=initial["type"],
                    method=method,
                    observed=p,
                    alternatives=len(candidates),
                    nested=len(aggs) > 1,
                )
            )
    return stats, cases


def run(root):
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        names = json.load(open(root / "sources.json"))
        paths = (root / "pages" / (k + ".json.gz") for k in names)
        for k, (counts, c) in zip(names, pool.map(analyze, paths, chunksize=8)):
            stats.update(counts)
            if c:
                cases[k] = c
    print(root.name, len(cases), stats, flush=True)
    (root / "call-components.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), ensure_ascii=False, indent=1) + "\n"
    )


if __name__ == "__main__":
    for v in sys.argv[1:]:
        run(Path(v))
