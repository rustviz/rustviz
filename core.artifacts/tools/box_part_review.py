"""Account for changes to the original reverse census, without changing its rules.

Compare every compiler instruction, even on unmarked exits. The original
census asks about an owning destructor as well as each field, and does not
index FieldEnd. Use the separately replayed place, instruction and entrance
to ask where a field drop now appears, without inferring one from its owner.
"""
import gzip
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path


def read(root, name):
    return json.load(gzip.open(root / (name + ".json.gz")))


def objections(root, shown):
    records = []
    for row in map(json.loads, gzip.open(root / "strict-changes.jsonl.gz")):
        change, program, mid, verdict, family, question, _, issue, text, *_ = row
        if change != "added":
            continue
        assert family == "drop"
        proof = [r for r in shown[program.replace("/", "__")]["records"] if r[2] == mid]
        assert proof, row
        if verdict == "contradicted":
            assert question == "dropped" and issue in ("part", "paths")
            assert all(r[1]["frequency"] == "Always" for r in proof)
            if issue == "paths":
                assert all(r[0][2] is not None for r in proof), row
        else:
            assert verdict == "undecided" and question == "stillmaybe"
            assert all(r[1]["frequency"] == "Sometimes" and r[4] for r in proof)
        records.append(dict(question=row, drops=[r[0] for r in proof]))
    return records


def review(a, b):
    old, new = (read(root, "drop-census-records") for root in (a, b))
    assert old.keys() == new.keys()
    boxes = read(b, "box-parts")
    shown = read(b, "box-part-marks")
    count = Counter()
    records = {}
    for program, before in old.items():
        after = new[program]
        assert len(before) == len(after)
        seen = defaultdict(list)
        for c in boxes.get(program, []):
            seen[c["body"], c["block"], "Box"].append([c["owner"], c["jump"], "deallocation", None])
        for ident, d, mid, role, forks in shown.get(program, {}).get("records", []):
            body, at, jump, local, bb = ident
            assert mid and local == d["field"]["local"]
            seen[body, bb, "Drop"].append([d["field"], jump, role, mid])
        for x, y in zip(before, after):
            assert x[:6] == y[:6], (program, x, y)
            count["compared"] += 1
            if x[6] == y[6]:
                continue
            key = tuple(y[:3])
            shown_on = seen[key]
            assert shown_on and all(row[0] == y[4] for row in shown_on), (program, x, y, shown_on)
            count["changed"] += 1
            count[" / ".join([y[2], x[6], y[6]])] += 1
            for place, jump, role, mid in shown_on:
                count[role] += 1
            records.setdefault(program, []).append(dict(before=x, after=y, evidence=shown_on))
    result = dict(counts=count, programs=len(records), records=records)
    if (b / "strict-changes.jsonl.gz").is_file():
        result["added_questions"] = objections(b, shown)
        print("New questions traced", len(result["added_questions"]))
    (b / "box-part-review.json").write_text(json.dumps(result, indent=1, ensure_ascii=False) + "\n")
    print(b.name, len(records), "programs", count)


if __name__ == "__main__":
    review(*map(Path, sys.argv[1:]))
