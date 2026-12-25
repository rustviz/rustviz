"""Account for changes in the reverse drop census when Boxes are emptied.

Keep the census result. For each entrance losing a positive drop explanation,
identify the actual dot with an independently replayed move. Nested Box
methods and drops of a payload can belong to the same original exit.
"""
import gzip
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import within


def main(before, after):
    a, b = (json.load(gzip.open(d / "drop-census-records.json.gz")) for d in (before, after))
    assert a.keys() == b.keys()
    names = {(key, old): new for key, changes in map(json.loads, gzip.open(after / "mark-pairs.jsonl.gz"))
             for old, _, new, _ in changes}
    proofs = {(key, name): data for key, name, _, _, data in json.load(gzip.open(after / "box-exits.json.gz"))}
    count = Counter()
    changes = []
    for key, items in a.items():
        for old, new in zip(items, b[key], strict=True):
            assert old[:6] == new[:6]
            if old[6] == new[6]:
                continue
            assert old[6] == "said" and new[6] in ("mark without explanation", "some entrances only")
            count[new[2] + " / " + new[6]] += 1
            affected = []
            for prior, now in zip(old[7], new[7], strict=True):
                assert prior[:2] == now[:2] and prior[4:] == now[4:]
                if prior[2] == now[2]:
                    continue
                assert prior[2] == "said" and now[2] == "mark without explanation"
                matched = []
                for previous in prior[3]:
                    mid = names.get((key, previous))
                    for rec in proofs.get((key, mid), []):
                        if rec["present"] or not within(new[4], rec["place"]):
                            continue
                        if new[2] == "Drop":
                            assert new[4] == rec["place"]
                        else:
                            assert new[4] != rec["place"]
                        matched.append([mid, rec["origin"], rec["gate"], rec["rows"]])
                assert matched, (key, new)
                affected.append([now[0], now[5], matched])
            assert affected
            changes.append([key, new[:7], affected])
    report = dict(normal=sum(map(len, a.values())), differences=len(changes), counts=count, matched=changes)
    (after / "box-reverse.json").write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    print(after.name, report["normal"], count)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
