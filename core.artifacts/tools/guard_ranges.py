"""Ask where a match binding is usable only through its guard reference.

Independently pair the compiler's RefForGuard with its user binding by
name and source span. Use the full HIR guard range even inside nested
branches. Examine guard dots, insertable lines, their proofs and hovers.
"""

from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from xml.etree.ElementTree import fromstring
import argparse, gzip, json, os


def contains(a, b):
    return a[0] <= b[0] and b[1] <= a[1]


def agrees(place, copy, label, subject, claim, text):
    if not claim or claim.get("read_only", False) != (not copy):
        return False
    what = claim.get("what", {})
    if (
        what.get("place") != place
        or what.get("text") != label
        or what.get("var") != subject
    ):
        return False
    sentence = (
        "you can only read " + label + " or borrow it immutably."
        if not copy
        else label + " can’t be reassigned or borrowed mutably."
    )
    return "Until the guard is done, " + sentence in text


def inspect(path):
    page = json.load(gzip.open(path))
    c = page["checks"]
    raw = {b["body"]: b for b in c["rustc"] if any(v["guard_ref"] for v in b["vars"])}
    stats = Counter()
    cases = []
    if not raw:
        return stats, cases
    ws = {w["body"]: w for w in c["witnesses"]}
    marks = defaultdict(list)
    items = {
        e.get("data-rv-id"): json.loads(e.get("data-rv-details"))["items"]
        for e in fromstring(page["timeline_panel"]).iter()
        if e.get("data-rv-details") and e.get("pointer-events") != "none"
    }
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        if m["kind"] != "Dot" and "Line" not in m["kind"]:
            continue
        col = m["on"].get("Column") if isinstance(m.get("on"), dict) else None
        if not col or col["body"] not in raw:
            continue
        for place in col["places"]:
            if not place["projection"]:
                marks[col["body"], place["local"]].append((m, mid, i, col["label"]))
    for b, data in raw.items():
        w = ws[b]
        for alias, v in enumerate(data["vars"]):
            if not v["guard_ref"]:
                continue
            stats["guard variables"] += 1
            use = v["source"]["callsite"]
            names = {name["name"] for name in v.get("names", [])}
            candidates = [
                i
                for i, a in enumerate(data["vars"])
                if not a["guard_ref"]
                and a["source"]["callsite"] == use
                and any(name["name"] in names for name in a["names"])
            ]
            choices = [
                (i, test[2][1])
                for i, test in enumerate(w["tests"])
                if test[2] and test[2][1] and contains(test[2][0], use)
            ]
            loans = {
                e.get("loan")
                for e in data["events"]
                if e["k"] == "Borrow" and e["store"]["local"] == alias
            }
            rec = dict(
                body=b,
                alias=alias,
                loans=sorted(loans, key=str),
                binding=candidates,
                source=use,
                guards=choices,
                points=[],
            )
            cases.append(rec)
            if len(candidates) != 1 or len(choices) > 1 or len(names) != 1:
                stats["ambiguous"] += 1
                continue
            a = candidates[0]
            guard = choices[0][1] if choices else None
            if not guard:
                stats["without source guard"] += 1
            label = next(iter(names))
            copy = data["vars"][a]["copy_type"]
            place = {"local": a, "projection": []}
            stats["copy" if copy else "move"] += 1
            stats["stores"] += len(loans)
            hits = set()
            seen = set()
            for m, mid, i, caption in marks[b, a]:
                dot = m["kind"] == "Dot"
                for n, cl in enumerate(page["claims"].get(mid, [])):
                    guard_claim = (
                        cl["claim"].get("Guard")
                        if isinstance(cl["claim"], dict)
                        else None
                    )
                    if not guard_claim:
                        continue
                    key = "dot" if dot else "line"
                    stats["guard " + key] += 1
                    lines = [
                        it["text"]
                        for it, ids in zip(items.get(mid, []), c["bullets"][str(i)])
                        if n in ids
                    ]
                    args = [place, copy, caption, label, guard_claim, "\n".join(lines)]
                    if not agrees(*args):
                        stats["wrong " + key] += 1
                        rec.setdefault("wrong", []).append([mid, n, guard_claim, lines])
                        continue
                    for j, other in enumerate(
                        [None, not copy, "__wrong__", "__wrong__", None, ""]
                    ):
                        wrong = args.copy()
                        wrong[j] = other
                        assert not agrees(*wrong)
                        stats["refused change"] += 1
                    if dot:
                        seen.add(mid)
                        continue
                    for k, r in c["steps"][str(i)][n]:
                        body, part = m["reason"]["parts"][k]
                        z = part["causes"][r]
                        state = z["data"].get("State")
                        if (
                            body != b
                            or not isinstance(state, dict)
                            or state.get("Here", {}).get("Guard")
                            != ({"read_only": False} | guard_claim)
                        ):
                            stats["other cause"] += 1
                            continue
                        at = z["at"]
                        hits.add(at)
                        if not guard or not contains(guard, w["places"][at][0]):
                            stats["outside"] += 1
                            rec.setdefault("outside", []).append(
                                [mid, at, w["places"][at][0]]
                            )
            rec["dots"] = sorted(seen)
            if not seen:
                stats["no dot"] += 1
            for row, n in w["insertions"].items():
                if not guard or not contains(guard, w["places"][n][0]):
                    continue
                now = bool(loans.intersection(w["active"][n]))
                row = int(row)
                lines = [
                    mid
                    for m, mid, _, _ in marks[b, a]
                    if "Line" in m["kind"] and m["rows"][0] < row <= m["rows"][1]
                ]
                result = "guard" if n in hits else ("other" if lines else "absent")
                stats["gaps"] += 1
                stats[result] += 1
                stats[result + (" active" if now else " inactive")] += 1
                rec["points"].append([row, n, result, now, lines])
    return stats, cases


def run(root):
    names = json.load(open(root / "sources.json"))
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        jobs = (root / "pages" / (k + ".json.gz") for k in names)
        for k, (count, rec) in zip(
            names, pool.map(inspect, jobs, chunksize=8), strict=True
        ):
            stats.update(count)
            if rec:
                cases[k] = rec
    (root / "guard-ranges.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(root, len(cases), stats, flush=True)
    return sum(
        stats[k]
        for k in (
            "other",
            "absent",
            "wrong dot",
            "wrong line",
            "outside",
            "no dot",
            "ambiguous",
            "other cause",
        )
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directories", nargs="+", type=Path)
    cli.add_argument("--baseline", action="store_true")
    args = cli.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} guard findings")
