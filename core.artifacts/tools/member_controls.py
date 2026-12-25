"""Require the event reader to reject missing or mismatched field evidence."""

import copy
import gzip
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from event_coverage import check
from intact_negative import cases, claim, page, parts


def edits(where):
    proof = "error unproved intact member"
    wrong = "error member with wrong place or condition"
    for mode, doc, _ in cases(where, where):
        if mode == "old":
            break
        if mode == "whole":
            yield mode, doc, None
        else:
            yield mode, doc, wrong if mode in ("wrong field", "payload frequency") else proof
    for mode in ("untracked", "wrong instruction", "different block", "unwind",
                 "different payload", "different condition", "wrong discriminant"):
        doc = page(where, "p_003589")
        w, raw, c = next((w, r, c) for w, r, c in parts(doc) if "intact" in c)
        pos = w["locations"][c["at"]]
        low = next(d for d in raw["runtime"] if not d["cleanup"] and d["at"] == pos
                   and d["place"] == c["place"] and d["runtime"][0] in c["blocks"])
        site = next(e for e in raw["events"] if e["k"] == "DropSite" and e["at"] == pos
                    and e["place"] == c["whole"])
        if mode == "untracked":
            site["tracked"] = False
        if mode == "wrong instruction":
            low["at"] = [-1, -1]
        if mode == "different block":
            low["runtime"][0] = -1
        if mode == "unwind":
            low["cleanup"] = True
        if mode == "different payload":
            low["place"] = copy.deepcopy(c["intact"]["place"])
        if mode == "different condition":
            claim(doc)[0]["frequency"] = "Sometimes"
        if mode == "wrong discriminant":
            w["discriminants"][str(w["cleanup"].index(c))] = []
        yield mode, doc, wrong if mode == "different condition" else proof


def main(where, output):
    results = {}
    with tempfile.TemporaryDirectory() as tmp:
        for mode, doc, expected in edits(where):
            path = Path(tmp) / (mode + ".json.gz")
            path.write_bytes(gzip.compress(json.dumps(doc).encode(), compresslevel=1, mtime=0))
            counts, examples = check(path)
            failures = {k: n for k, n in counts.items() if k.startswith("error")}
            results[mode] = failures
            if expected is None:
                assert not failures and counts["confirmed intact member"], counts
            else:
                assert failures.get(expected), (mode, expected, failures)
    output.write_text(json.dumps(results, indent=2) + "\n")
    print(len(results) - 1, "alterations detected, unchanged original accepted")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
