"""Replay every variant test in tests/rare/nested_drop_choices.rs.

The independent compiler inventory exposes the MIR discriminant read
and its switch. For each possible continuation, ask whether this exact
drop instruction is reachable without another visit to the same test.
No claims, row numbers or rustc dataflow results enter this search.
"""

import gzip
import json
import sys
from collections import Counter
from pathlib import Path


def reaches(graph, start, end, stop):
    seen = {stop}
    todo = [start]
    while todo:
        n = todo.pop()
        if n in seen:
            continue
        if n == end:
            return True
        seen.add(n)
        todo.extend(bb for bb, _ in graph[n]["targets"])
    return False


def trace(raw, place, i, bb):
    [read] = [
        a
        for a in raw["events"]
        if a.get("op") == "Discriminant" and a["input"] == place
    ]
    n, k = read["at"]
    t = raw["blocks"][n]
    assert t["end"] == [n, k + 1] and t["tested"] == read["place"]
    # Code::B has index 1 and its explicit repr(u8) discriminant is 66.
    value = 66 if raw["name"] == "coded" and place["projection"] else i
    arms = dict(t["switch"])
    selected = arms[str(value)]
    possible = {x for x, _ in t["targets"] if reaches(raw["blocks"], x, bb, n)}
    assert selected in possible and reaches(raw["blocks"], 0, n, None)
    return dict(
        place=place,
        index=i,
        discriminant=value,
        test=n,
        selected=selected,
        reaches=sorted(possible),
    )


def audit(raw, w):
    tests = w["discriminants"]
    depth = 1 if raw["name"] == "field" else 2
    [i] = [k for k, ls in tests.items() if len(ls) == depth]
    c = w["cleanup"][int(i)]
    target = c["place"]
    bb = w["locations"][c["at"]][0]
    path = target["projection"]
    actual = []
    for n, step in enumerate(path):
        if "downcast" not in step:
            continue
        place = {"local": target["local"], "projection": path[:n]}
        tag = step["downcast"]
        proof = trace(raw, place, tag, bb)
        [possible] = [
            options for enum, v, options in tests[i] if place == enum and v == tag
        ]
        assert tag in possible and (len(proof["reaches"]) > 1) == (len(possible) > 1)
        actual.append(proof)
    assert len(actual) == depth
    alternate = any(len(t["reaches"]) > 1 for t in actual)
    grade = "Sometimes" if alternate else "Always"
    values = [v for _, v in c["inputs"]]
    assert values and all(
        v["present"] and not v["partial"] and not v["absent"] for v in values
    )
    assert c["original"] == "Sometimes" and c["frequency"] == grade
    assert c["guarded"] == (alternate and not c["replaced"])
    assert any(
        e["place"] == target and e["runtime"][0] in c["blocks"] and not e["cleanup"]
        for e in raw["runtime"]
    )
    return dict(
        block=bb, target=target, frequency=grade, replaced=c["replaced"], tests=actual
    )


def main(page, out):
    checks = json.load(gzip.open(page))["checks"]
    raw = {r["body"]: r for r in checks["rustc"]}
    proofs = {}
    for w in checks["witnesses"]:
        b = raw[w["body"]]
        if b["name"] == "main":
            continue
        proofs[b["name"]] = audit(b, w)
    counts = Counter((v["frequency"], v["replaced"]) for v in proofs.values())
    print(
        len(proofs),
        "functions,",
        sum(len(v["tests"]) for v in proofs.values()),
        "variant tests,",
        counts,
    )
    assert set(proofs) == set(
        "nested named shared generic fallible inner_only overwrite guarded carrying rebuilt field coded alias assigned".split()
    )
    (out / "nested.json").write_text(
        json.dumps(proofs, indent=2, sort_keys=True) + "\n"
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
