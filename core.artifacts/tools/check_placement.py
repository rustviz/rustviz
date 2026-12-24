"""Follow the same 20 misplaced transfers and changes across page versions.

Match by body, exact MIR location and operand ordinal. Require the mark's
row to be that of the operand in the separate compiler record.
"""

from pathlib import Path
import re, json, gzip, sys
from collections import Counter

here = Path(__file__).resolve().parents[1]
old = json.load(gzip.open(here / "written/after/increases.json.gz"))
edits = {
    (k, m): [s, ed]
    for k, m, s, ed in json.load(open(here / "written/after/increases-checked.json"))["copies"]
}
target = Path(sys.argv[1])


def measure(prev):
    k = prev["file"]
    proof = prev["proof"]
    group = "assignment" if prev["group"] == "reason changes" else "operand"
    result = dict(
        file=k,
        before=prev["mark"],
        before_row=prev["row"],
        group=group,
        instruction=proof["at"],
        body=proof["body"],
        operand=proof["operand"],
        expected=proof["line"],
        code=proof["code"],
    )
    if group == "operand":
        name, reads = edits[k, prev["mark"]]
        assert reads[1][0] == proof["line"] and reads[1][1][0] == 0 and reads[2][1][0] != 0
        result.update(binding=name, probes=reads)
    doc = json.load(gzip.open(target / "pages" / (k + ".json.gz")))
    a = doc["checks"]
    w = next(w for w in a["witnesses"] if w["body"] == proof["body"])
    matches = []
    for mid, i in a["marks"]["elements"]:
        mid = mid.replace(chr(57344), "")
        if (":dot:" if group == "assignment" else ":arrow:") not in mid:
            continue
        mark = a["marks"]["list"][i]
        if not any(s["claim"] == prev["claim"] for s in doc["claims"].get(mid, [])):
            continue
        for body, part in mark["reason"]["parts"]:
            if body != proof["body"]:
                continue
            for q in part["causes"]:
                operand = q["fact"].get("Access")
                if not operand or operand["index"] != proof["operand"]:
                    continue
                if w["locations"][operand["at"]] != proof["at"]:
                    continue
                matches.append((mid, mark["rows"][0]))
    result["marks"] = matches
    result["exact"] = len(matches) == 1 and matches[0][1] == proof["line"]
    return result


results = [
    measure(prev)
    for prev in old
    if prev["group"] == "reason changes" or (prev["file"], prev["mark"]) in edits
]
assert len(results) == 20
for r in results:
    if not r["exact"]:
        print(r["before"], r["expected"], r["marks"])
print(target.name, "placement", Counter((r["group"], r["exact"]) for r in results))
(target / "placement.json").write_text(json.dumps(results, indent=2, ensure_ascii=False) + "\n")
