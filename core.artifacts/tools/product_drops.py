"""Start at every normal drop operand. If it covers a partially moved
product, require the surviving fields, exact instruction and an explanation
of the right strength for each one. Check the subject of every UntilDrop
claim separately, including claims in a shared bullet.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import argparse, gzip, json, os, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import actual, drawn, origin, within
from checked_drops import paths
from necessary_drops import tag


def parts(parent, drop, holes):
    for p in drop:
        if len(p["projection"]) != len(parent["projection"]) + 1 or not within(
            parent, p
        ):
            continue
        if any(p != h and within(p, h) for h in holes):
            yield from parts(p, drop, holes)
        else:
            yield p


def faults(record):
    issues = []
    left = record["answers"]
    if Counter(tag(a["place"]) for a in left) != Counter(
        tag(a["place"]) for a in record["fields"]
    ):
        issues.append("missing or different field")
    for expected in record["fields"]:
        field = expected["place"]
        for a in left:
            if a["place"] != field:
                continue
            if (
                a["instruction"] != record["operand"]
                or a["at"] != record["at"]
                or a["bb"] != record["bb"]
            ):
                issues.append("instruction")
            possible = {bits[0] for bits, _ in expected["paths"]}
            if not possible:
                issues.append("no path")
                continue
            frequency = (
                "Sometimes"
                if len(possible) > 1
                else "Always" if True in possible else "Never"
            )
            if a["frequency"] != frequency:
                issues.append("wrong certainty")
            if bool(a["said"]) != (True in possible):
                issues.append("missing or extra claim")
    return issues


def trial(stats, rec):
    assert not faults(rec)
    for i, a in enumerate(rec["answers"]):

        def altered(**fields):
            return [*rec["answers"][:i], dict(a, **fields), *rec["answers"][i + 1 :]]

        wrong = {
            "deleted": rec["answers"][:i] + rec["answers"][i + 1 :],
            "instruction": altered(instruction=a["place"]),
            "field": altered(place=rec["operand"]),
            "frequency": altered(
                frequency="Sometimes" if a["frequency"] == "Always" else "Always"
            ),
            "claim": altered(said=[] if a["said"] else [1]),
        }
        for what, values in wrong.items():
            assert faults(dict(rec, answers=values)), (what, rec)
            stats["refused " + what] += 1


def opened(body, r, event):
    q = actual(body, r)
    if q not in event["drop_parts"]:
        return
    # A moved child with its own glue can open a different ladder.
    # Here only a hole outside every child with glue forces us to
    # look through the MIR operand into its individual fields.
    holes = [
        h
        for h in event["absent"]
        if within(q, h)
        and h != q
        and h not in event["drop_parts"]
        and all(
            isinstance(s, dict) and "field" in s
            for s in h["projection"][len(q["projection"]) :]
        )
    ]
    if not holes:
        return
    fields = list(parts(q, event["drop_parts"], holes))
    if fields:
        return q, holes, fields


def check(program):
    page, source = program
    p = json.load(gzip.open(page))
    c = p["checks"]
    tables = {w["body"]: w for w in c["witnesses"]}
    stats = Counter()
    marks = None
    records = []
    for body in c["rustc"]:
        n = body["body"]
        drops = {tuple(e["at"]): e for e in body["events"] if e["k"] == "DropSite"}
        for r in body["runtime"]:
            if r["cleanup"] or not r["glue"]:
                continue
            stats["normal drops"] += 1
            at = origin(r)
            if at not in drops:
                continue
            candidate = opened(body, r, drops[at])
            if not candidate:
                continue
            operand, holes, fields = candidate
            bb = r["runtime"][0]
            w = tables.get(n)
            stats["products"] += 1
            if marks is None:
                marks = drawn(p, Path(source).read_text().encode())
            groups = defaultdict(list)
            if w:
                for i, u in enumerate(w["cleanup"]):
                    if (
                        bb in u["blocks"]
                        and not u["destructor"]
                        and tuple(w["locations"][u["at"]]) == at
                    ):
                        groups[u["jump"]].append((i, u))
            if not groups:
                groups[None] = []
            for jump, same in groups.items():
                stats["entrances"] += 1
                stats["fields"] += len(fields)
                rec = dict(
                    body=n,
                    name=body["name"],
                    bb=bb,
                    at=at,
                    operand=operand,
                    jump=jump,
                    holes=holes,
                    fields=[],
                    answers=[],
                )
                for f in fields:
                    ways = (
                        paths(body, w, same[0][1], [f], "checked_targets")
                        if same
                        else []
                    )
                    rec["fields"].append(dict(place=f, paths=ways))
                for i, u in same:
                    ids = [
                        mid
                        for mid, pt, places, ok in marks[n, i]
                        if ok
                        and pt == u["at"]
                        and any(within(col, u["place"]) for col in places)
                    ]
                    rec["answers"].append(
                        dict(
                            index=i,
                            place=u["place"],
                            instruction=u.get("instruction", u["place"]),
                            frequency=u["frequency"],
                            bb=bb,
                            at=tuple(w["locations"][u["at"]]),
                            said=ids,
                        )
                    )
                rec["errors"] = faults(rec)
                if rec["errors"]:
                    stats["bad products"] += 1
                else:
                    trial(stats, rec)
                records.append(rec)
    return stats, records, durations(p, tables, stats)


def durations(p, tables, stats):
    rows = []
    indices = dict(p["checks"]["marks"]["elements"])
    for mid, claims in p["claims"].items():
        for z in claims:
            for claim in [z["claim"], *z.get("also", [])]:
                if "UntilDrop" not in claim:
                    continue
                r = claim["UntilDrop"]
                m = p["checks"]["marks"]["list"][indices[mid]]
                holder = r["holder"].get("place")
                w = tables[m["body"]]
                ends = {
                    x["from"]
                    for x in w["releases"]
                    if x["loan"] == r["loan"] and x["cause"]["drop"] is not None
                }
                obs = [
                    u
                    for u in w["cleanup"]
                    if u["at"] in ends and u["frequency"] != "Never"
                ]
                subjects = [
                    (
                        u.get("intact", {}).get("place", u["place"])
                        if u["in_parts"] or not u["owner"]
                        else u["owner"][0]
                    )
                    for u in obs
                ]
                stats["duration"] += 1
                stats["right holder" if holder in subjects else "different holder"] += 1
                if holder and holder["projection"]:
                    stats["field holder"] += 1
                if any(u["replaced"] for u in obs):
                    stats["replacement"] += 1
                if holder in subjects:
                    assert dict(holder, local=-1) not in subjects
                    stats["refused holder"] += 1
                rows.append(
                    dict(
                        mid=mid,
                        claim=r,
                        body=m["body"],
                        sites=sorted(ends),
                        subjects=subjects,
                    )
                )
    return rows


def run(root):
    result = {"stats": Counter(), "products": {}, "durations": {}}
    keys = json.load(open(root / "sources.json"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, (s, rows, durations) in zip(
            keys,
            pool.map(
                check,
                [(root / "pages" / (k + ".json.gz"), p) for k, p in keys.items()],
                chunksize=8,
            ),
            strict=True,
        ):
            result["stats"].update(s)
            if rows:
                result["products"][k] = rows
            if durations:
                result["durations"][k] = durations
    (root / "product-drops.json").write_text(json.dumps(result, indent=1) + "\n")
    print(root, result["stats"], flush=True)
    return result["stats"]["bad products"] + result["stats"]["different holder"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pages", type=Path, nargs="+")
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    errors = sum(run(root) for root in args.pages)
    if errors and not args.baseline:
        sys.exit(1)
