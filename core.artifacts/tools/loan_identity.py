"""Exercises for two loans with a common ending, on the emitted dot and arrow."""

import gzip
import json
import sys
from pathlib import Path
from xml.etree import ElementTree


def verify(folder, program, row, name, ids):
    q = json.load(gzip.open(folder / "pages" / (program + ".json.gz")))
    marks = q["checks"]["marks"]
    words = {
        e.get("data-rv-id"): e.get("data-tooltip-text")
        for e in ElementTree.fromstring(q["timeline_panel"]).iter()
    }
    kinds = set()
    for mid, i in marks["elements"]:
        m = marks["list"][i]
        if (m["rows"] or [0])[0] != row:
            continue
        if mid.split("@", 1)[0].split(">")[-1] != name:
            continue
        ends = [
            c["claim"]["BorrowEnds"]
            for c in q["claims"][mid]
            if "BorrowEnds" in c["claim"]
        ]
        if ends:
            assert len(ends) == 1, ends
            e = ends[0]
            assert len(e["of"]) == 1 and sorted(e["loans"]) == ids, (program, mid, e)
            assert words[mid].count("borrow of " + name + " ends here.") == 1
            kinds.add(mid.split(":")[-2])
            print(program, mid, e["loans"], words[mid])
    assert kinds == {"arrow", "dot"}, (program, kinds)


root = Path(sys.argv[1])
verify(root, "field_two_lenders_arms_1354", 28, "s1", [2, 5])
verify(root, "stored_inputs_1888", 19, "q", [3, 7])
