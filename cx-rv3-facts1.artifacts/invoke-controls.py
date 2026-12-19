"""Mutation checks for nested call, receiver and input links.

Require the control to break the intended inference in the isolated
invocation rule. No product log is involved.
"""
from pathlib import Path
import sys
import os
import hashlib
from collections import Counter
from dataclasses import replace
from types import SimpleNamespace

sys.path.insert(0, "scripts")
import rv3_readback as rb
from rv3_observe import Body, pointer_targets
from rv3_invocations import invocations

run = Path(os.environ["RUNDIR"])
root = run / "big"
rb.args = SimpleNamespace(view=root, work=root/"inspect", tests=Path("rustviz-plugin/tests"),
    combos=run/"dirs/task/ref/combos/programs", generated=root/"generated", examples=root/"examples")
rb.driver = hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
rb.viewer = rb.digest(Path("rustviz-lib/src/helpers.js").read_bytes())
counter = Counter()


def exercise(cache, name, owner, yes):
    d = rb.Drawing(cache, cache/(name+".rs.z"))
    marks = d.marks
    raw = d.bodies[owner]

    def observe():
        b = Body(d, raw, list(pointer_targets(d)))
        invocations(b)
        return b

    b = observe()
    print(name, owner, b.conclusions)
    if not yes:
        assert not b.conclusions
        return
    assert len(b.conclusions) == (3 if owner == 53 else 1)
    if any(x["k"] == "RuntimeDrop" and not x["cleanup"] for x in b.events):
        assert not any(b.reasons[i] for i in b.kind["RuntimeDrop"])
    main, cites, _ = b.conclusions[0]
    producer, issue, _, rec, at, end, drop = main
    selected = {i for item in b.conclusions for i in item[0]}
    counter["observed"] += 1

    def check(label, target):
        z = observe()
        assert not z.reasons[target], (name, label, z.conclusions)
        counter[label] += 1

    def alter(ix, key, value, target):
        old = raw["events"]
        changed = [dict(e, **{key: value}) if e == b.events[ix] else e for e in old]
        assert old != changed
        raw["events"] = changed
        check(key, target)
        raw["events"] = old

    alter(end, "successor", [0, 0], issue)
    alter(rec, "ordinal", 2, issue)
    alter(issue, "kind", "Mut", end)
    alter(issue, "store", b.events[producer]["place"], end)
    alter(drop, "replace", True, drop)
    alter(producer, "callee", "other", at)
    alter(at, "callable", "FnOnce", at)
    alter(at, "successor", [0, 0], end)
    if len(b.conclusions) > 1:
        (read, stage, move), _, _ = b.conclusions[1]
        build, packed = b.conclusions[2][0]
        assert selected == set(main) | {read, stage, move, build, packed}
        alter(move, "ordinal", 1, read)
        alter(read, "copy_type", True, move)
        alter(packed, "place", b.events[read]["place"], move)
    for indices, citations, _ in b.conclusions[:2]:
        i, *ranges = citations[0]
        m = marks[i]
        for style in range(2):
            for j in range(*[ranges[style][0], sum(ranges[style])]):
                words = list(m.words)
                a = rb.clauses(words[style])[j]
                words[style] = words[style].replace(a, "Unrelated event.")
                d.marks = [replace(q, words=words) if q is m else q for q in marks]
                check("style " + str(style), indices[0])
        for key, value in (("line", m.line+1), ("hit", None), ("lane", "55555.1")):
            d.marks = [replace(q, **{key: value}) if q is m else q for q in marks]
            check(key, indices[0])
        d.marks = marks


cache = root/sys.argv[1]
exercise(cache, "closure_field_call", 11, True)
exercise(cache, "rv3_facts_review_1833", 53, True)
print(dict(counter))
