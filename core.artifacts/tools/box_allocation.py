"""Retest the old allocation proofs even after the page describes the value.

Apply the frozen Box judge and its damage cases to its original questions
using the post-change compiler dump. This is a check of the method calls.
Do not apply the old claims to the new page or adjust any strict counts.
"""
from collections import Counter, defaultdict
from pathlib import Path
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "judge"))
import boxes
from evidence import Page


def main(before, after):
    sources = json.loads((before / "sources.json").read_bytes())
    later = json.loads((after / "sources.json").read_bytes())
    jobs = defaultdict(list)
    count = Counter()
    checked = []
    with ((before / "instruction-proof.jsonl").open() as raw,
          (before / "trace.jsonl").open() as trace,
          (before / "review9.jsonl").open() as reviewed):
        for i, (item, record, verdict) in enumerate(zip(raw, trace, reviewed, strict=True)):
            v = json.loads(verdict)
            if v[1] != boxes.title:
                continue
            q = json.loads(item)
            r = json.loads(record)
            assert q[0] == "review" and q[2] == v[2] == r["file"] and q[3] == v[3] == r["id"]
            jobs[q[2]].append((i, q, r, v[-1]))
    for k, work in jobs.items():
        old = Page(before, k, sources[k])
        new = Page(after, k, later[k])
        for i, q, r, original in work:
            x = old.question(i, q, r)
            y = x.change(b=new.bodies[x.b.id])
            proof = boxes.prove(y)
            assert proof and proof == original == boxes.prove(x), (k, q[3])
            checked.append([k, x.mid, proof])
            for label, wrong in boxes.plant(y, proof):
                assert wrong != y and not boxes.prove(wrong), (k, label)
                count[label] += 1
    assert checked and count.total() == 5 * len(checked)
    out = dict(allocations=len(checked), programs=len(jobs), detected=count, records=checked)
    (after / "box-allocation.json").write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n")
    print(len(checked), "original allocation questions", count.total(), "changes detected")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
