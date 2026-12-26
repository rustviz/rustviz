"""Compare live lender lines with moves and later uses of siblings.

Read rustc's events at the last use, then find the clause applying
after a different field left this local. Keep same-lifetime fields
of the remaining value for review.
"""

from collections import defaultdict, Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, sys, os, json, argparse

sys.path.insert(0, str(Path(__file__).parent))
from prior_values import one_pass


def inspect(path):
    c = json.load(gzip.open(path))["checks"]
    raw = {b["body"]: b for b in c["rustc"]}
    lines = defaultdict(list)
    count = Counter()
    cases = []
    for mid, i in c["marks"]["elements"]:
        mark = c["marks"]["list"][i]
        if "Line" not in mark["kind"]:
            continue
        for b, part in mark["reason"]["parts"]:
            for cause in part["causes"]:
                state = cause["data"].get("State", {})
                if not isinstance(state, dict):
                    continue
                lent = state.get("Here", {}).get("Lent", {})
                if not lent:
                    continue
                for name in lent["by"]:
                    key = name.get("place")
                    if key and not key["projection"]:
                        lines[b, key["local"], lent["loan"].get("loan")].append(
                            (cause["at"], mid, lent.get("indirect", False))
                        )
    for w in c["witnesses"]:
        body = w["body"]
        if not w["releases"]:
            continue
        loc = {tuple(x): p for p, x in enumerate(w["locations"])}
        moves = defaultdict(list)
        uses = defaultdict(list)
        for e in raw[body]["events"]:
            place = e.get("place")
            if (
                not place
                or not place["projection"]
                or "field" not in place["projection"][0]
            ):
                continue
            at = loc.get(tuple(e["at"]))
            if at is None:
                continue
            local = place["local"]
            field = place["projection"][0]["field"]
            if e["k"] == "Move":
                moves[local].append((at, field, e.get("type")))
            if e["k"] not in ("DropSite", "Mention", "End", "Close", "StorageDead"):
                uses[local, at].append((field, e["k"], e.get("type")))
        reach = one_pass(w)
        for r in w["releases"]:
            last = (r.get("cause") or {}).get("last", [])
            n = r["from"]
            loan = r["loan"]
            for local in last:
                for field, kind, ty in uses[local, n]:
                    count["at field"] += 1
                    for p, old, src in moves[local]:
                        if field == old or p == n or not reach(p, p, n):
                            continue
                        count["after sibling"] += 1
                        if not src or "&" not in src:
                            continue
                        count["after reference field"] += 1
                        marks = [
                            (a, mid, b)
                            for a, mid, b in lines[body, local, loan]
                            if a != p and reach(p, a, n)
                        ]
                        if marks:
                            count["marks"] += len(marks)
                            count["kept"] += sum(z[-1] for z in marks)
                        cases.append(
                            dict(
                                body=body,
                                loan=loan,
                                local=local,
                                moved=[p, old, src],
                                last=[n, field, kind, ty],
                                marks=marks,
                            )
                        )
    return count, cases


def run(root):
    stats = Counter()
    cases = {}
    keys = json.load(open(root / "sources.json"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        files = (root / "pages" / (k + ".json.gz") for k in keys)
        for k, (s, rows) in zip(
            keys, pool.map(inspect, files, chunksize=12), strict=True
        ):
            stats.update(s)
            if rows:
                cases[k] = rows
    (root / "remaining-reference.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(root.name, len(cases), stats, flush=True)


if __name__ == "__main__":
    for p in sys.argv[1:]:
        run(Path(p))
