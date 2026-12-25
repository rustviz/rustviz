"""Link each additional verdict to the affected mark and the checked MIR store.

Keep the original judge's verdict. Replay with the compact files in after/.
"""
import gzip
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from replacements import causes, event


def run(path):
    proofs = json.loads((path / "replacements.json").read_text())
    assert not proofs["counts"].get("error")
    assert not json.loads((path / "replacement-marks.json").read_text())["errors"]
    pages = dict(map(json.loads, gzip.open(path / "mark-pairs.jsonl.gz")))
    # A renamed dot can also carry an unrelated drop. Its proof must differ
    # only in the ID of the dot, on every entrance.
    for key, issue, old, new in proofs["issues"]:
        assert issue == "changed evidence"
        rename = {a: b for a, _, b, _ in pages[key] if a and b and a != b}
        for route in old[-1]:
            route[3] = [rename.get(s, s) for s in route[3]]
        assert old == new
    rows, counts = [], Counter()
    for raw in gzip.open(path / "strict-changes.jsonl.gz"):
        direction, program, mid, verdict, what, form, *rest = json.loads(raw)
        key = program.replace("/", "__")
        marks = {b: new[0] for _, _, b, new in pages[key] if new and b}
        if direction != "added":
            assert verdict == "confirmed"
            continue
        mark = marks[mid]
        found = set()
        for p in proofs["records"][key]:
            body = p["body"]
            if body != mark["body"]:
                continue
            if form == "old":
                match = mid == p["dot"] and any(c["fact"] == {"Cleanup": p["cleanup"]}
                                                for c in causes(mark, body))
            elif form == "lend":
                match = mid == p["dot"] and verdict == "confirmed"
            else:
                assert form in {"moves", "newvalue", "building"}
                if mid == p["dot"]:
                    match = any(event(c).get("Store") in p["receipt"] for c in causes(mark, body))
                else:
                    match = any(c in causes(mark, body) for arrow in p["arrows"]
                                for c in causes(marks[arrow], body) if event(c).get("Transfer"))
            if match:
                found.add((body, p["block"], p["assignment"]))
        assert found, (program, mid, verdict, form)
        counts[verdict + "/" + form] += 1
        rows.append([program, mid, verdict, form, sorted(found)])
    result = dict(counts=counts, links=rows)
    (path / "replacement-review.json").write_text(json.dumps(result, indent=1, ensure_ascii=False) + "\n")
    print(counts, "linked", len(rows))


if __name__ == "__main__":
    run(Path(sys.argv[1]))
