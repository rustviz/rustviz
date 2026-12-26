"""Compare an operand and the receipt for the same delivered value.

Use local and projection identities, MIR points, method and the final
mark-to-claim links. Preserve repetitions, including deliveries of the
same name more than once. Count separate arms and arrows independently.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring
import argparse, gzip, json, os


def place(name):
    key = name.get("place")
    if key is not None:
        return (key["local"], json.dumps(key["projection"], sort_keys=True))


def joined(a, b):
    return (
        a["claim"] == b["claim"]
        and a["may"] == b["may"]
        and a["when"] == b["when"]
        and a["piece"] == b["piece"]
        and a["answer"] == b["answer"]
        and bool(a["text"])
        and a["text"] == b["text"]
    )


def inspect(path):
    p = json.load(gzip.open(path))
    c = p["checks"]
    counts = Counter()
    sources = defaultdict(list)
    stores = defaultdict(list)
    results = []
    items = None
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        dot = m["kind"] == "Dot"
        if not dot and "Arrow" not in m["kind"]:
            continue
        for j, claim in enumerate(p["claims"].get(mid, [])):
            if not isinstance(claim["claim"], dict):
                continue
            kind = next(iter(claim["claim"]))
            if kind not in ("Moves", "CopiedTo"):
                continue
            for k, z in c["steps"][str(i)][j]:
                b, part = m["reason"]["parts"][k]
                r = part["causes"][z]
                ev = r["data"].get("Event", {})
                what = ev.get("what", {})
                give = what.get("Transfer", {}).get("Give")
                store = what.get("Store", {})
                method = "Move" if kind == "Moves" else "Copy"
                recv = store.get("Moved" if method == "Move" else "Copied")
                if give:
                    to = give["to"]
                    if "Place" not in to["value"] or "Column" not in to["at"]:
                        continue
                    src = place(give["from"]["value"])
                    dest = place(to["value"]["Place"])
                    origin = r["at"]
                    end = to["at"]["Column"][1]
                    role = "source" if dot else "arrow"
                elif recv:
                    src = place(recv["from"])
                    dest = place(recv["what"])
                    end = r["at"]
                    origin = r.get("supplier", end)
                    role = "store"
                else:
                    continue
                if src is None or dest is None:
                    continue
                key = (b, method, origin, end, src, dest)
                counts[method + " " + role] += 1
                if src == dest:
                    counts["self " + method + " " + role] += 1
                side = sources if give else stores
                rec = dict(
                    mid=mid,
                    i=i,
                    claim=j,
                    role=role,
                    piece=r.get("piece"),
                    may=ev["may"],
                    when=ev["when"],
                    forks=r.get("forks"),
                    answer=claim,
                )
                side[key].append(rec)

    def words(rec):
        nonlocal items
        if items is None:
            items = {
                e.get("data-rv-id"): json.loads(e.get("data-rv-details"))["items"]
                for e in fromstring(p["timeline_panel"]).iter()
                if e.get("data-rv-details")
            }
        rec["text"] = [
            d["text"]
            for d, ids in zip(items.get(rec["mid"], []), c["bullets"][str(rec["i"])])
            if rec["claim"] in ids
        ]

    for key, send in sources.items():
        if key in stores:
            continue
        b, method, u, v, src, dest = key
        for a in send:
            if a["role"] != "source":
                continue
            counts["source without named receipt " + method] += 1
            if src != dest:
                continue
            counts["self without named receipt " + method] += 1
            words(a)
            results.append(
                dict(key=key, layout="no named receipt", source=a, store=None)
            )
    for key, deliveries in stores.items():
        b, method, u, v, src, dest = key
        send = sources[key]
        if not send:
            counts["without pair"] += 1
        for a in send:
            for d in deliveries:
                relation = (
                    "together"
                    if a["mid"] == d["mid"]
                    else "arrow" if a["role"] == "arrow" else "apart"
                )
                counts["paired " + relation] += 1
                if a["may"] != d["may"] or a["when"] != d["when"]:
                    counts["disagree " + relation] += 1
                same = a["piece"] == d["piece"]
                if not same:
                    counts["different pieces " + relation] += 1
                if relation != "together" and src != dest and same:
                    continue
                words(a)
                words(d)
                if relation == "together":
                    ok = joined(a, d)
                    counts["agree" if ok else "separate"] += 1
                    if ok:
                        for kind, bad in [
                            ("claim", -1),
                            ("piece", [-2, -1]),
                            ("may", not d["may"]),
                            ("when", "another"),
                            ("answer", {}),
                            ("text", []),
                        ]:
                            assert not joined(a, {**d, kind: bad})
                            counts["refused change"] += 1
                results.append(dict(key=key, layout=relation, source=a, store=d))
    return counts, results


def run(root):
    names = json.load(open(root / "sources.json"))
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        jobs = (root / "pages" / (k + ".json.gz") for k in names)
        for key, (count, rec) in zip(
            names, pool.map(inspect, jobs, chunksize=7), strict=True
        ):
            stats.update(count)
            if rec:
                cases[key] = rec
    (root / "transfer-pairs.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(root, len(cases), dict(stats), flush=True)
    return stats["separate"]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directories", nargs="+", type=Path)
    cli.add_argument("--baseline", action="store_true")
    args = cli.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} same-dot deliveries to check")
