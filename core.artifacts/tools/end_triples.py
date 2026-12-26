"""Check the two dots and arrow for *every issue* in end_probes.py.
Expected subjects, alternatives, mode and issue count come from the raw
loans of the argument locals. These controls borrow one of three inputs
on each way to the last use of t. The same lender chosen on all arms
must be stated without "may", even with distinct loan numbers.
"""

from collections import Counter
from pathlib import Path
from xml.etree.ElementTree import fromstring
import json, gzip, sys, argparse


def obligations(b):
    by_index = {
        i: v["names"][0]["name"]
        for i, v in enumerate(b["vars"])
        if v["arg"] and v["ty"].endswith("String")
    }
    assert set(by_index.values()) == set("abc")
    loans = {}
    for r in b["loans"]:
        p = r["place"]
        if p["projection"] or p["local"] not in by_index:
            continue
        assert r["kind"] == "Shared" or r["kind"].startswith("Mut ")
        loans[r["loan"]] = (
            by_index[p["local"]],
            "Shared" if r["kind"] == "Shared" else "Mutable",
        )
    assert loans
    possible = len(set(loans.values())) > 1
    return loans, possible


def claims(p):
    c = p["checks"]
    ids = dict(c["marks"]["elements"])
    for el in fromstring(p["timeline_panel"]).iter():
        mid = el.get("data-rv-id")
        if mid not in ids:
            continue
        i = ids[mid]
        m = c["marks"]["list"][i]
        for j, s in enumerate(p["claims"].get(mid, [])):
            for a in [s["claim"], *s.get("also", [])]:
                if "BorrowEnds" not in a:
                    continue
                q = a["BorrowEnds"]
                on = m["on"]["Column"]["label"]
                to = None if m["to"] is None else m["to"]["Column"]["label"]
                data = json.loads(el.get("data-rv-details") or "{}")
                bullets = [
                    data["items"][k]
                    for k, g in enumerate(c["bullets"][str(i)])
                    if j in g
                ]

                yield dict(
                    mid=mid,
                    kind=m["kind"],
                    ends=(on, to),
                    loans=q["loans"],
                    names=[n["text"] for n in q["of"]],
                    how=q["how"],
                    may=s.get("may", False),
                    bullets=bullets,
                )


def compare(loans, possible, rows):
    expected = Counter()
    for i, (name, _) in loans.items():
        for side in [("Arrow", "t", name), ("Dot", "t", None), ("Dot", name, None)]:
            expected[i, side] += 1
    seen = Counter()
    bad = set()
    for row in rows:
        for i in row["loans"]:
            seen[i, (row["kind"], *row["ends"])] += 1
            if i not in loans:
                continue
            name, how = loans[i]
            if row["names"] != [name]:
                bad.add("subject")
            if row["how"] != how:
                bad.add("mode")
            if row["may"] != possible:
                bad.add("certainty")
            kind = "immutable" if how == "Shared" else "mutable"
            tail = "may end" if possible else "ends"
            text = f" {kind} borrow of {name} {tail} here."
            if not any(text in b["text"] and b.get("pieces") for b in row["bullets"]):
                bad.add("hover")
    if seen != expected:
        bad.add("missing, excess or wrong endpoint")
    return sorted(bad)


def audit(d):
    cases = {}
    stats = Counter()
    for key in json.load(open(d / "sources.json")):
        file = d / "pages" / (key + ".json.gz")
        stats["programs"] += 1
        if not file.exists():
            stats["undrawn"] += 1
            continue
        p = json.load(gzip.open(file))
        (b,) = [b for b in p["checks"]["rustc"] if b["name"] == "f"]
        loans, possible = obligations(b)
        assert Counter(k for k, _ in loans.values()) == Counter(key.split("_")[-2])
        rows = list(claims(p))
        issues = compare(loans, possible, rows)
        cases[key] = dict(loans=loans, possible=possible, rows=rows, issues=issues)
        stats["issues"] += len(loans)
        if issues:
            stats["wrong"] += 1
            stats.update(issues)
            continue
        stats["correct"] += 1
        stats["optional programs" if possible else "certain programs"] += 1
        for i, z in enumerate(rows):
            for label, edit in [
                ("missing", None),
                ("swapped", dict(ends=z["ends"][::-1])),
                ("and", dict(names=z["names"] + ["other"])),
                (
                    "changed mode",
                    dict(how="Mutable" if z["how"] == "Shared" else "Shared"),
                ),
                ("wrong verb", dict(may=not z["may"])),
                ("no source", dict(bullets=[])),
                (
                    "wrong words",
                    dict(bullets=[dict(text="This line may read t.", pieces=[1])]),
                ),
            ]:
                mutated = (
                    rows[:i]
                    + ([] if edit is None else [dict(z, **edit)])
                    + rows[i + 1 :]
                )
                assert compare(loans, possible, mutated)
                stats["refused " + label] += 1
    (d / "end-triples.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(d, stats, flush=True)
    return stats["wrong"] + stats["undrawn"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pages", type=Path, nargs="+")
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    if sum(map(audit, args.pages)) and not args.baseline:
        sys.exit(1)
