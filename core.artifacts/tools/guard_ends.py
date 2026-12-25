"""Follow every original scope conflict through the two later changes.

Preserve the earlier test's exact requirements. If the drop evidence or
a jump itself changed, match it to the independent record for that step.
"""

from pathlib import Path
from collections import Counter
import json, sys, gzip

sys.path.insert(0, str(Path(__file__).parent))
from shared_ends import read, compare, find, facts


def audit(case, base, prior, after, nested, trace):
    name = case["program"]
    x = read(base, name)
    y = read(prior, name)
    z = read(after, name)
    old = dict(facts(x, [find(x, case["mark"])]))

    def matched(doc):
        marks = [m for m in doc["marks"]["list"] if m["kind"] == "Dot"]
        data = {}
        for key, v in facts(doc, marks):
            if key not in old:
                continue
            if key in data:
                assert data[key] == v
            data[key] = v
        assert data.keys() == old.keys()
        return data

    before = matched(y)
    final = matched(z)
    # Check all fields and all effects. No event may disappear.
    for (b, i), rec in before.items():
        if old[b, i]["raw"] != rec["raw"]:
            [v] = [
                v
                for v in nested["changes"][name]
                if v["point"] == rec["point"]
                and v["change"].get("frequency") == [old[b, i]["raw"], rec["raw"]]
                and v["part"]
                == next(w for w in y["witnesses"] if w["body"] == b)["cleanup"][i][
                    "place"
                ]
            ]
            assert v["verified"]
        for f in ("body", "cleanup", "point", "jump", "marked", "old_value"):
            assert rec[f] == old[b, i][f]
    if before == final:
        effects = [k["effect"] for k in final.values()]
        sites = [(v["jump"], v["marked"][1]) for v in final.values()]
        if all(v["old_value"] for v in final.values()):
            label = "separate assignments"
        elif len(set(sites)) > 1:
            assert len({tuple(v["marked"]) for v in final.values()}) > 1
            label = "separate jumps"
        else:
            assert all(v == "IfPresent" for v in effects) and all(
                v["forks"] for v in final.values()
            )
            label = "conditional"
    else:
        assert x["rustc"] == y["rustc"] == z["rustc"]
        assert len(before) == len(final) == 2
        differing = [k for k in final if before[k] != final[k]]
        assert len(differing) == 1
        key = differing[0]
        assert {n for n in before[key] if before[key][n] != final[key][n]} == {
            "marked",
            "jump",
        }
        [w] = [w for w in z["witnesses"] if w["body"] == key[0]]
        assert w["locations"][before[key]["jump"]] == trace["guard_cleanup"]
        assert w["locations"][final[key]["point"]] == trace["rejected"]["location"]
        assert w["places"][final[key]["point"]][3] == "Continue"
        assert len({tuple(v["marked"]) for v in final.values()}) == 2
        assert [
            v["effect"] for v in sorted(final.values(), key=lambda v: v["marked"])
        ] == [r[2] for r in trace["after"]]
        label = "rejected guard"
    try:
        compare(x, z, case)
    except AssertionError:
        assert before != final or any(
            v["raw"] != old[k]["raw"] for k, v in before.items()
        )
        strict = False
    else:
        strict = True
    return dict(
        program=name, mark=case["mark"], result=label, unchanged_evidence=strict
    )


if __name__ == "__main__":
    base, prior, after, out = map(Path, sys.argv[1:])
    data = json.loads((out.parent / "nested/nested-delta.json").read_text())
    trace = json.loads((out / "guard-path.json").read_text())
    reports = [
        x
        for x in map(
            json.loads, (base / "reader-findings.jsonl").read_text().splitlines()
        )
        if x["rule"] == "hover_contradict_drop"
    ]
    records = [audit(x, base, prior, after, data, trace) for x in reports]
    print(
        len(records),
        Counter(r["result"] for r in records),
        Counter(r["unchanged_evidence"] for r in records),
    )
    (out / "guard-ends.json").write_text(
        json.dumps(records, sort_keys=True, indent=2) + "\n"
    )
