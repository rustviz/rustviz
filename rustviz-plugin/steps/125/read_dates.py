#!/usr/bin/env python3
"""read_dates.py PAGE.json...: does each date on a page have its mark?

"This borrow of x ends on L9" promises a mark in the column of x on
row 9 that ends a borrow, on each way the sentence stands for. This
reader knows the SVG alone, no record of the page or of its check.
"""
import json
import re
import sys
import xml.etree.ElementTree as ET

# Every sentence about the end of the borrow names its rows like this.
# With three or more, it is "on L48 or earlier": the last one only.
DATES = re.compile(r"ends on L(\d+)\b(?: or L(\d+)\b)?")
ENDS = re.compile(r"ends here|goes out of scope|has returned|gets? |assign|moves?d? |is dropped")


def read(path):
    tree = ET.fromstring(json.load(open(path))["timeline_panel"])
    marks = [m for m in tree.iter() if m.get("data-rv-label") and m.get("data-rv-line")]
    ends = {}
    for m in marks:
        if m.get("data-rv-kind") != "dot" or not ENDS.search(m.get("data-tooltip-text", "")):
            continue
        key = m.get("data-rv-body"), m.get("data-rv-label"), int(m.get("data-rv-line"))
        ends[key] = ends.get(key, 0) | int(m.get("data-rv-ways") or "1", 16)
    asked, bad = 0, []
    for m in marks:
        ways = int(m.get("data-rv-ways") or "1", 16)
        for sentence in re.split(r"(?<=\.) ", m.get("data-tooltip-text", "")):
            found = DATES.search(sentence)
            if not found:
                continue
            asked += 1
            rows = [int(n) for n in found.groups() if n]
            here = [ends.get((m.get("data-rv-body"), m.get("data-rv-label"), n), 0) for n in rows]
            if not all(w & ways for w in here):
                bad.append(f"{path} L{m.get('data-rv-line')} {m.get('data-rv-label')}: {sentence}")
    return asked, bad


if __name__ == "__main__":
    total, wrong = 0, []
    for p in sys.argv[1:]:
        n, bad = read(p)
        total, wrong = total + n, wrong + bad
    print("\n".join(wrong[:20]))
    print(f"{total} dates, {len(wrong)} without a mark")
    sys.exit(bool(wrong))
