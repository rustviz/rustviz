"""Check every back arrow at a DropSite, including the extra arrows
from temporary owners. Get each end of the arrow from the completed
drawing. Require a matching BorrowSet entry, LoanEnd, original Drop and
owner in the elaborated MIR. Also try exchanging owner and lender.
"""

from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import gzip, json, os, sys

root = Path(sys.argv[1])


def verify(b, here, there, loan, at):
    es = [e for e in b["events"] if e["at"] == at]
    issued = next(x for x in b["loans"] if x["loan"] == loan)
    if not any(x["k"] == "LoanEnd" and x["loan"] == loan and not x["imaginary"] for x in es):
        return "wrong loan"
    d = next(x for x in es if x["k"] == "DropSite")
    if not d.get("drop_live"):
        return "not live at drop"
    if not any(d["place"] == p for p in here):
        return "wrong owner"
    if not any(p["local"] == issued["place"]["local"] for p in there):
        return "wrong lender"
    if not any(
        x["at"] == at
        and not x["cleanup"]
        and d["place"]["local"] in (x["place"]["local"], (x["saved"] or {}).get("local"))
        for x in b["runtime"]
    ):
        return "no elaborated drop"
    return "matched"


def one(k):
    doc = json.loads(gzip.decompress((root / "pages" / (k + ".json.gz")).read_bytes()))
    checks = doc["checks"]
    w = {b["body"]: b for b in checks["witnesses"]}
    raw = {b["body"]: b for b in checks["rustc"]}
    marks = checks["marks"]
    results = []
    for mid, idx in marks["elements"]:
        m = marks["list"][idx]
        if m["kind"] != "Arrow":
            continue
        for b, part in m["reason"]["parts"]:
            for r in part["causes"]:
                if "End" not in r["fact"]:
                    continue
                ix = r["fact"]["End"]
                x = w[b]["releases"][ix]
                at = w[b]["locations"][x["from"]]
                d = next(
                    (e for e in raw[b]["events"] if e["k"] == "DropSite" and e["at"] == at), None
                )
                if d is None:
                    continue
                a = m["on"]["Column"]
                c = m["to"]["Column"]
                assert a["body"] == b and c["body"] == b
                here, there = a["places"], c["places"]
                case = dict(
                    file=k,
                    body=b,
                    mark=mid,
                    index=ix,
                    loan=x["loan"],
                    at=at,
                    source=here,
                    target=there,
                    owner=d["place"],
                    temporary=str(d["place"]["local"]) in w[b]["temporaries"],
                )
                case["result"] = verify(raw[b], here, there, x["loan"], at)
                case["exchanged"] = verify(raw[b], there, here, x["loan"], at)
                results.append(case)
    # Also check the opposite inclusion. A visible end at the
    # destruction of a visible carrier needs an actual return arrow.
    def key(body, place):
        return body, json.dumps(place, sort_keys=True)

    shown = {
        key(c["body"], p)
        for _, idx in marks["elements"]
        for m in (marks["list"][idx],)
        if m["kind"] == "Header" and "Column" in m["on"]
        for c in (m["on"]["Column"],)
        for p in c["places"]
    }
    drawn = {(r["body"], r["index"]) for r in results}
    expected = set()
    for mid, idx in marks["elements"]:
        m = marks["list"][idx]
        if m["kind"] != "Dot":
            continue
        for b, part in m["reason"]["parts"]:
            for r in part["causes"]:
                if "End" not in r["fact"]:
                    continue
                i = r["fact"]["End"]
                x = w[b]["releases"][i]
                at = w[b]["locations"][x["from"]]
                d = next((e for e in raw[b]["events"] if e["k"] == "DropSite" and e["at"] == at), None)
                if not d or not d.get("drop_live") or key(b, d["place"]) not in shown:
                    continue
                lender = next(l["place"] for l in raw[b]["loans"] if l["loan"] == x["loan"])
                if lender["local"] == d["place"]["local"]:
                    continue
                if (d["place"]["local"] in x["last"]
                        and any(not e["cleanup"] and e["at"] == at for e in raw[b]["runtime"])):
                    expected.add((b, i))
    assert expected <= drawn, (k, expected - drawn)
    for r in results:
        r["required_at_dot"] = (r["body"], r["index"]) in expected
    return results


if __name__ == "__main__":
    keys = sorted(json.load(open(root / "sources.json")))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = [r for part in pool.map(one, keys, chunksize=12) for r in part]
    (root / "drop-returns.json.gz").write_bytes(
        gzip.compress(
            json.dumps(results, ensure_ascii=False, separators=(",", ":")).encode(), mtime=0
        )
    )
    for kind in (False, True):
        subset = [x for x in results if x["temporary"] == kind]
        print(
            root.name,
            "from",
            "temporary" if kind else "binding",
            len(subset),
            "in",
            len({x["file"] for x in subset}),
            Counter(x["result"] for x in subset),
            "swapped",
            Counter(x["exchanged"] for x in subset),
        )
