"""Check which named restrictions are supported by a lifetime alone.

Use the recorded NLL constraints and, separately, the order of the
compiler's stores to find holders which cannot have received this loan.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import os, json, gzip, argparse
from xml.etree.ElementTree import fromstring


def ordering(w, body):
    stores = defaultdict(set)
    issues = {}
    locations = {tuple(loc): p for p, loc in enumerate(w["locations"])}
    for event in body["events"]:
        at = locations.get(tuple(event["at"]))
        if at is None:
            continue
        if event["k"] == "Borrow":
            issues[event["loan"]] = at
        if event["k"] in ("Parameter", "Assignment", "CallResult") and event.get(
            "place"
        ):
            stores[event["place"]["local"]].add(at)
    edges = defaultdict(list)
    for a, b in w["edges"]:
        edges[a].append(b)

    def reaches(a, b):
        todo = [a]
        seen = {a}
        while todo:
            p = todo.pop()
            if p == b:
                return True
            for n in edges[p]:
                if n not in seen:
                    seen.add(n)
                    todo.append(n)
        return False

    def earlier(loan, holder):
        made = issues.get(loan)
        assignments = sorted(stores[holder])
        return dict(
            stores=assignments,
            issued=made,
            before=bool(
                made is not None
                and assignments
                and all(reaches(q, made) and not reaches(made, q) for q in assignments)
            ),
        )

    return earlier


def explains(typed, indirect, how, possible, name, labels):
    if not typed or not indirect or len(labels) != 1:
        return False
    text = labels[0]
    what = "immutable" if how == "Shared" else "mutable"
    phrase = " may be kept alive by " if possible else " is kept alive by "
    return (
        " " + what + " borrow of " in text
        and phrase in text
        and name in text.split(phrase, 1)[1]
    )


def inspect(path):
    page = json.load(gzip.open(path))
    c = page["checks"]
    raw = {b["body"]: b for b in c["rustc"]}
    ws = {b["body"]: b for b in c["witnesses"]}
    tied = {b: {(p, l, h): r for p, l, h, drop, r in w["ties"]} for b, w in ws.items()}
    counts = Counter()
    records = []
    before = {}
    items = None
    for mid, i in c["marks"]["elements"]:
        mark = c["marks"]["list"][i]
        if "Line" not in mark["kind"]:
            continue
        for n, cl in enumerate(page["claims"].get(mid, [])):
            if not isinstance(cl["claim"], dict):
                continue
            borrow = cl["claim"].get("Borrowed")
            if not borrow:
                continue
            counts["restrictions"] += 1
            indirect = borrow.get("indirect", False)
            if indirect:
                counts["kept"] += 1
            loan = borrow.get("loan")
            if not isinstance(loan, int):
                continue
            for h in borrow["by"]:
                key = h.get("place")
                if not key or key["projection"]:
                    continue
                holder = key["local"]
                how = borrow["how"]
                may = borrow["may"]
                kind = "possible" if may else "certain"
                counts[kind + " holders"] += 1
                found = []
                for part, j in c["steps"][str(i)][n]:
                    b, x = mark["reason"]["parts"][part]
                    z = x["causes"][j]
                    link = tied[b].get((z["at"], loan, holder))
                    if link is None:
                        continue
                    source = z["data"]["State"]["Here"]["Lent"]
                    found.append(
                        dict(
                            body=b,
                            point=z["at"],
                            via=link,
                            indirect=source.get("indirect", False),
                        )
                    )
                if not found:
                    continue
                b = found[0]["body"]
                if b not in before:
                    before[b] = ordering(ws[b], raw[b])
                order = before[b](loan, holder)
                tag = "reference" if raw[b]["vars"][holder]["ref"] else "aggregate"
                counts[kind + " tied"] += 1
                counts["tied " + how] += 1
                counts["tied " + tag] += 1
                if order["before"]:
                    counts[kind + " earlier"] += 1
                    counts[kind + " earlier " + tag] += 1
                if items is None:
                    items = {
                        e.get("data-rv-id"): json.loads(e.get("data-rv-details"))[
                            "items"
                        ]
                        for e in fromstring(page["timeline_panel"]).iter()
                        if e.get("data-rv-details")
                    }
                labels = [
                    item["text"]
                    for item, ns in zip(items[mid], c["bullets"][str(i)], strict=True)
                    if n in ns
                ]
                typed = all(r["indirect"] for r in found)
                if typed:
                    counts["kept evidence"] += 1
                if indirect:
                    counts["kept claim"] += 1
                args = [typed, indirect, how, may, h["text"], labels]
                ok = explains(*args)
                if ok:
                    for index, wrong in enumerate(
                        [
                            False,
                            False,
                            "Shared" if how == "Mutable" else "Mutable",
                            not may,
                            "missing holder",
                            [],
                        ]
                    ):
                        fault = args.copy()
                        fault[index] = wrong
                        assert not explains(*fault)
                        counts["refused change"] += 1
                counts["pass" if ok else "disagree"] += 1
                records.append(
                    dict(
                        mid=mid,
                        loan=loan,
                        may=may,
                        holder=holder,
                        name=h["text"],
                        indirect=indirect,
                        how=how,
                        labels=labels,
                        kind=tag,
                        **order,
                        reasons=found,
                    )
                )
    return counts, records


def run(root):
    names = json.load(open(root / "sources.json"))
    counts = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        files = (root / "pages" / (k + ".json.gz") for k in names)
        for k, (stats, r) in zip(
            names, pool.map(inspect, files, chunksize=9), strict=True
        ):
            counts.update(stats)
            if r:
                cases[k] = r
    (root / "lifetime-holders.json").write_text(
        json.dumps(dict(stats=counts, cases=cases), indent=1) + "\n"
    )
    print(root.name, len(names), len(cases), counts, flush=True)
    return counts["disagree"]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directories", nargs="+", type=Path)
    cli.add_argument("--baseline", action="store_true")
    args = cli.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} attributions still to check")
