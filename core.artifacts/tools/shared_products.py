"""Replay the acyclic product controls over both successors of the real if.

Each reference has one MIR origin. Construct tuple and enum fields by
operand number, project on access, and check every lender sentence against
the state on every incoming way. No local region or borrow ID is needed.
"""
import gzip
import json
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from shared_lines import edges


def path(p):
    return (p["local"], *(q["field"] for q in p["projection"]))


def read(before, src):
    prefix = path(src)
    return {k[len(prefix):]: v for k, v in before.items() if k[:len(prefix)] == prefix}


def walk(t):
    cfg = edges(t)
    events = defaultdict(list)
    for event in t["events"]:
        events[tuple(event["at"])].append(event)
    paths = defaultdict(list)
    pending = [((0, 0), {}, ())]
    while pending:
        at, values, route = pending.pop()
        paths[at].append((values, route))
        ev = events[at]
        writes = [e for e in ev if e["k"] in ("Assignment", "CallResult")]
        after = values.copy()
        for e in ev:
            if e["k"] not in ("Assignment", "CallResult", "ScopeEnd", "Move"):
                continue
            dst = path(e["place"])
            after = {p: v for p, v in after.items() if p[:len(dst)] != dst}
        if writes:
            write, = writes
            dst = path(write["place"])
            for e in ev:
                if e["k"] == "Borrow":
                    assert e["loan"] is None and e["kind"] == "Shared"
                    assert e["store"] == write["place"]
                    assert e["place"]["projection"] == ["deref"]
                    src = e["place"]["local"]
                    if t["vars"][src]["static"]:
                        after[dst] = e["place"]
                    else:
                        assert t["vars"][src]["immutable_ref"]
                        after[dst] = values[src,]
                if e["k"] in ("Copy", "Move") and write["k"] == "Assignment":
                    offset = ()
                    if write["aggregate"]:
                        assert write["aggregate"]["kind"] in ("tuple", "enum")
                        offset = (e["ordinal"],)
                    for suffix, value in read(values, e["place"]).items():
                        after[dst + offset + suffix] = value
        for nxt in cfg[at]:
            via = route
            if len(cfg[at]) > 1:
                assert not route and len(cfg[at]) == 2
                via = (at[0], nxt[0])
            pending.append((nxt, after, via))
    return paths


def check(page):
    marks = page["checks"]["marks"]
    witnesses = {w["body"]: w for w in page["checks"]["witnesses"]}
    raw = {t["body"]: t for t in page["checks"]["rustc"]}
    results, models, errors = [], {}, []
    for mid, index in marks["elements"]:
        mark = marks["list"][index]
        for body, group in mark["reason"]["parts"]:
            for c in group["causes"]:
                if "Line" not in c["fact"]:
                    continue
                state = c["data"]["State"]
                loan = state.get("Here", {}).get("Lent") if isinstance(state, dict) else None
                if not loan:
                    continue
                if body not in models:
                    models[body] = walk(raw[body])
                at = tuple(witnesses[body]["locations"][c["at"]])
                assert c["fact"]["Line"][1] == {"Before": c["at"]}
                what = loan["loan"]["what"]
                for holder in loan["by"]:
                    outcomes = [(way, what["place"] in read(env, holder["place"]).values())
                                for env, way in models[body][at]]
                    assert outcomes
                    possible = not all(ok for way, ok in outcomes)
                    result = [mid, raw[body]["name"], at, holder["text"], outcomes, loan["may"]]
                    results.append(result)
                    if possible != loan["may"] or not any(ok for way, ok in outcomes):
                        errors.append(result)
                    elif possible:
                        proof, = c["forks"]
                        assert {((proof["at"], target), i == 0) for i, target in enumerate(proof["along"])} == set(outcomes)
    return {"counts": dict(checked=len(results), possible=sum(r[-1] for r in results),
                           errors=len(errors)), "records": results, "errors": errors}


if __name__ == "__main__":
    directory = Path(sys.argv[1])
    data = check(json.load(gzip.open(directory / "pages/products.json.gz")))
    (directory / "shared-products.json").write_text(json.dumps(data, indent=1) + "\n")
    print(data["counts"])
    assert data["counts"]["checked"] and not data["errors"]
