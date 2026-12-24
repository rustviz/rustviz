"""Can the owner be present on a path where its payload isn't initialized?

Read the findings of event_coverage.py unchanged. For each disputed
decision require both a compiler discriminant test excluding this
payload, and an initialized root at the drop on that very predecessor.
Inspect the SVG subject and confirm the elaborated, guarded payload drop.
"""

import gzip, json, sys
from pathlib import Path
from copy import deepcopy


def check(raw, w, c):
    owner = c["whole"]
    place = c["place"]
    assert c["owner"] == [owner, "Always"] and c["guarded"] and not c["replaced"]
    assert c["original"] == c["frequency"] == "Sometimes"
    assert c["moves"] == [] and not owner["projection"]
    assert place["local"] == owner["local"]
    tag = place["projection"][0]["downcast"]
    assert len(place["projection"]) == 2 and "field" in place["projection"][1]
    at = w["locations"][c["at"]]
    (event,) = [
        e
        for e in raw["events"]
        if e["k"] == "DropSite" and e["at"] == at and e["place"] == owner
    ]
    assert event["tracked"] and event["drop_live"] and not event["replace"]
    proof = []
    for (edge, part), root in zip(c["inputs"], c["owner_inputs"], strict=True):
        a, b = w["edges"][edge["Along"]]
        start, end = w["locations"][a][0], w["locations"][b][0]
        assert end == at[0]
        (arrival,) = [s for s in event["arrivals"] if s["via"] == [start, end]]
        (payload,) = [v for v in arrival["parts"] if v["place"] == place]
        assert arrival["root"] and not arrival["absent"]
        assert (
            root["stored"]
            and root["present"]
            and not root["absent"]
            and not root["partial"]
        )
        assert not part["absent"] and not part["partial"] and part["stored"]
        assert payload["init"] == part["present"] and not payload["absent"]
        info = {"predecessor": start, "arrival": arrival, "part": payload}
        if not payload["init"]:
            # This proof demands a direct, unambiguous outcome. Any
            # intervening store or join invalidates it.
            assert w["locations"][a] == [start, 0] and raw["blocks"][start]["end"] == [
                start,
                0,
            ]
            ancestors = [x for x, y in w["edges"] if y == a]
            (src,) = ancestors
            bb, i = w["locations"][src]
            block = raw["blocks"][bb]
            assert block["end"] == [bb, i] and i > 0
            (test,) = [
                e
                for e in raw["events"]
                if e["at"] == [bb, i - 1] and e["k"] == "Assignment"
            ]
            assert (
                test["place"] == block["tested"]
                and test["input"] == owner
                and test["op"] == "Discriminant"
            )
            assert block["otherwise"] != start
            (outcome,) = [v for v, target in block["switch"] if target == start]
            (chosen,) = [v for v in test["variants"] if v["tag"] == outcome]
            assert chosen["empty"] and not chosen["parts"] and chosen["index"] != tag
            (other,) = [v for v in test["variants"] if v["index"] == tag]
            assert place in other["parts"] and not other["empty"]
            assert sorted(c["variants"]) == sorted([tag, chosen["index"]])
            info.update(test=test, bb=bb, choice=chosen["name"])
        proof.append(info)
    assert {q["part"]["init"] for q in proof} == {True, False}
    (drop,) = [
        d
        for d in raw["runtime"]
        if d["at"] == at and d["place"] == place and not d["cleanup"]
    ]
    assert (
        drop["glue"]
        and drop["guard"]["on"] == drop["runtime"][0]
        and drop["guard"]["off"] != drop["runtime"][0]
    )
    assert c["blocks"] == [drop["runtime"][0]]
    return dict(at=at, proof=proof, drop=drop)


def main():
    src, target = map(Path, sys.argv[1:])
    disputed = json.loads((src / "event-coverage.json").read_bytes())
    errors = {k: n for k, n in disputed["counts"].items() if k.startswith("error")}
    label = "error invalid guarded payload"
    examples = disputed["examples"][label]
    assert errors == {label: [len(examples), len(examples)]} and examples
    proofs = {}
    for k, (_, c) in examples:
        page = json.load(gzip.open(src / "pages" / (k + ".json.gz")))["checks"]
        (w,) = [x for x in page["witnesses"] if c in x["cleanup"]]
        (raw,) = [x for x in page["rustc"] if x["body"] == w["body"]]
        evidence = check(raw, w, c)
        roles = [
            e["data"]["Event"]
            for mark in page["marks"]["list"]
            for b, part in mark["reason"]["parts"]
            if b == w["body"]
            for e in part["causes"]
            if e["fact"] == {"Cleanup": w["cleanup"].index(c)}
        ]
        assert roles and all(
            r["what"]["Leaves"]["what"]["place"] == c["whole"]
            and "Dropped" in r["what"]["Leaves"]["then"]
            and not r["may"]
            for r in roles
        )
        evidence["page"] = roles
        bad = deepcopy(raw)
        next(
            e
            for e in bad["events"]
            if e["k"] == "Assignment"
            and e["op"] == "Discriminant"
            and e["input"] == c["whole"]
        )["variants"].reverse()
        for v in next(
            e
            for e in bad["events"]
            if e["k"] == "Assignment"
            and e["op"] == "Discriminant"
            and e["input"] == c["whole"]
        )["variants"]:
            v["tag"] = str(1 - int(v["tag"]))
        try:
            check(bad, w, c)
        except AssertionError:
            evidence["rejected reversed discriminants"] = True
        else:
            raise AssertionError("accepted opposite discriminants")
        proofs[k] = evidence
    print(len(proofs), "additional proofs, subject is the whole owner")
    (target / "guarded-parts.json").write_text(json.dumps(proofs, indent=2) + "\n")


if __name__ == "__main__":
    main()
