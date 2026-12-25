"""Account for differences beyond the tuple-field comparison.

Retain every difference from nested_delta. Prove the additional cases
using the switch and the two sets of MIR successors (actual and checked).
"""

from pathlib import Path
from collections import Counter
import sys, gzip, json

sys.path.insert(0, str(Path(__file__).parent))
from nested_delta import check


def fork_changes(left, right, switch, arms, blocks):
    if left == right:
        return 0
    if isinstance(left, list):
        return sum(
            fork_changes(x, y, switch, arms, blocks)
            for x, y in zip(left, right, strict=True)
        )
    assert type(left) == type(right) == dict and left.keys() == right.keys()
    if "along" in right:
        assert {k for k in right if left[k] != right[k]} == {"at", "along"}
        assert right["at"] == switch and right["along"] == arms
        real = lambda bb: {p[0] for p in blocks[bb]["targets"]}
        checked = lambda bb: {p[0] for p in blocks[bb]["checked_targets"]}
        assert real(switch) == set(arms)
        old = left["at"]
        assert old == arms[0] and len(real(old)) == 1
        assert checked(old) == set(left["along"]) and checked(old) - real(old) == {
            arms[1]
        }
        return 1
    return sum(fork_changes(left[k], right[k], switch, arms, blocks) for k in right)


def review(name, old, new, flags, items):
    key, err, records = check(old, new, name)
    assert err == flags and records == items
    a, b = [
        json.load(gzip.open(d / "pages" / (name + ".json.gz")))["checks"]
        for d in (old, new)
    ]
    [entry] = items
    [variant] = entry["checks"]
    assert entry["drops"] and variant["available"] == variant["reaches"] == [0, 1]
    assert variant["enum"] == dict(local=entry["part"]["local"], projection=[])
    [switch] = variant["tests"]
    [raw] = [t for t in b["rustc"] if t["name"] == entry["body"]]
    [w] = [w for w in b["witnesses"] if w["body"] == raw["body"]]
    [prior] = [u for u in a["witnesses"] if u["body"] == w["body"]]
    [c] = [
        z
        for z in w["cleanup"]
        if z["place"] == entry["part"] and z["at"] == entry["point"]
    ]
    assert c["original"] == c["frequency"] == "Sometimes"
    assert not c["replaced"] and c["inputs"]
    delta = entry["change"]
    if "variants" in delta:
        assert delta["variants"] == [None, [0, 1]]
    result = dict(switch=switch, block=raw["blocks"][switch]["end"])
    if set(delta) == {"variants"}:
        assert c["in_parts"] and not c["guarded"] and c["owner"][1] == "Sometimes"
        assert any(v["present"] and v["absent"] for _, v in c["inputs"])
        result["case"] = "both tags recorded, flag already uncertain"
    else:
        assert delta["guarded"] == [False, True] and c["guarded"]
        assert all(
            v["present"] and not v["absent"] and not v["partial"]
            for _, v in c["inputs"]
        )
        if "frequency" in delta:
            assert set(delta) == {"frequency", "guarded", "variants"} and delta[
                "frequency"
            ] == ["Always", "Sometimes"]
            assert not c["in_parts"] and c["owner"] == [c["whole"], "Always"]
            result["case"] = "new tag test after mutable loan"
        else:
            assert (
                delta == dict(guarded=[False, True]) and c["member"] and c["in_parts"]
            )
            blocks = raw["blocks"]
            arms = [
                dict(blocks[switch]["switch"])[str(variant["tag"])],
                blocks[switch]["otherwise"],
            ]
            changed = [
                fork_changes(x, y, switch, arms, blocks)
                for x, y in [(prior["paths"], w["paths"]), (a["marks"], b["marks"])]
            ]
            assert changed == [1, 2]
            assert Counter(flags) == Counter(
                ["unaccounted change", "checks marks", "witness paths"]
            )
            result.update(
                case="actual split instead of imaginary pattern edge",
                targets=arms,
                path_changes=changed[0],
                mark_changes=changed[1],
            )
            return result
    assert flags == ["unaccounted change"]
    return result


if __name__ == "__main__":
    old, new, out = map(Path, sys.argv[1:])
    report = json.loads((out / "nested-delta.json").read_text())
    results = {
        name: review(name, old, new, flags, report["changes"][name])
        for name, flags in report["errors"].items()
    }
    print(
        len(results), "additional cases", Counter(r["case"] for r in results.values())
    )
    (out / "nested-review.json").write_text(
        json.dumps(results, indent=2, sort_keys=True) + "\n"
    )
