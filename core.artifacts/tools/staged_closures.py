"""Check both ends of each newly disputed transfer in the type-name change."""

import gzip
import json
from pathlib import Path
import sys

root, folder = map(Path, sys.argv[1:3])
verdicts = json.load(gzip.open(folder / "disputes.json.gz"))
proof = []
for program, mark, _, why, *_ in verdicts["passage endpoints"]["added"]:
    page = json.load(gzip.open(root / "pages" / (program + ".json.gz")))
    checks = page["checks"]
    marks = checks["marks"]
    arrow = marks["list"][dict(marks["elements"])[mark]]
    b = next(b for b in checks["rustc"] if arrow["body"] == b["body"])
    table = next(w for w in checks["witnesses"] if arrow["body"] == w["body"])
    [(_, reason)] = arrow["reason"]["parts"]
    [cause] = reason["causes"]
    at = table["locations"][cause["fact"]["Access"]["at"]]
    [place] = arrow["to"]["Column"]["places"]
    local = place["local"]
    var = b["vars"][local]
    assert arrow["kind"] == "Arrow" and not place["projection"]
    assert arrow["to"]["Column"]["label"] == "the temporary closure"
    assert (
        var["ty"].startswith("{closure@") and var["needs_drop"] and not var.get("names")
    )
    events = [e for e in b["events"] if e["at"] == at]
    source = arrow["on"]
    if "Function" in source:
        action = "CallResult"
        [store] = [e for e in events if e["k"] == action]
        assert store["callee"] == source["Function"]
        sent = store["callee"]
    else:
        action = "Assignment"
        [store] = [e for e in events if e["k"] == action]
        assert store["op"] == "Use"
        [operand] = [e for e in events if e["k"] == "Move"]
        [sent] = source["Column"]["places"]
        assert operand["place"] == sent and not operand["copy_type"]
        assert b["vars"][sent["local"]]["ty"] == var["ty"]
    assert store["place"] == place
    assert store["place"] != dict(place, local=0)
    dropped = [
        e["runtime"]
        for e in b["runtime"]
        if e.get("place") == place and not e["cleanup"]
    ]
    assert dropped
    calls = [
        e["at"]
        for e in b["events"]
        if e["k"] == "Move" and e["op"] == "Call" and e["place"] == place
    ]
    if action == "Assignment":
        assert calls and at not in calls
    proof.append(
        dict(
            program=program,
            arrow=mark,
            objection=why,
            body=b["name"],
            instruction=at,
            kind=action,
            origin=sent,
            destination=place,
            later_call=calls,
            drop_in_elaborated_mir=dropped,
        )
    )
print("new endpoint objections checked", len(proof))
(folder / "endpoints.json").write_text(json.dumps(proof, indent=2) + "\n")
