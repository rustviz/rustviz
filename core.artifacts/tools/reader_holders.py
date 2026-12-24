"""Repeat every closure holder objection with the reader's exact operation.

The other holders can be references to a whole value competing with a
field borrow. Check a disjoint field separately in holders_and_captures. Preserve any errors outside the insertion as well.
"""

import sys, os, gzip, json
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from reader_followup import findings, root, dest, lines, compile_copy


def ask(q):
    name = q["program"]
    mid = q["mark"]
    n = q["line"]
    page = json.load(gzip.open(root / "pages" / (name + ".json.gz")))
    marks = page["checks"]["marks"]
    mark = marks["list"][dict(marks["elements"])[mid]]
    col = mark["on"]["Column"]
    x = col["label"]
    hdrs = [
        key
        for key, index in marks["elements"]
        if key.startswith("hdr:") and marks["list"][index]["on"]["Column"] == col
    ]
    assert len(hdrs) == 1, (name, hdrs)
    claims = [c["claim"] for c in page["claims"][hdrs[0]]]
    fixed = any(
        "NotMut" in c or "ImmutableReference" in c.get("Declared", {}).get("rule", {})
        for c in claims
    )
    assert x == q["sentence"].split()[0]
    if "borrowed mutably" in q["sentence"]:
        stmt = f"let _ = core::hint::black_box(&{x});"
    elif fixed:
        stmt = f"core::mem::drop({x});"
    else:
        stmt = f"let _ = core::hint::black_box(&mut {x});"
    base = compile_copy(name, lines(name), [x], n, "let _ = ();")
    assert not base["errors"]
    edit = compile_copy(name, lines(name), [x], n, stmt)
    before, after = [set(tuple(x[:3]) for x in d["fields"]) for d in (base, edit)]
    here = [
        code
        for code, msg, spans in edit["errors"]
        if any(r == n and primary for r, c, primary, label in spans)
    ]
    captures = [
        raw["vars"][1].get("captures")
        for raw in page["checks"]["rustc"]
        if raw["body"] == mark["body"]
    ]
    status = "same capture"
    if here:
        status = "direct refusal"
    elif before - after and after - before:
        status = "changed capture"
    elif edit["errors"]:
        status = "refusal elsewhere"
    return dict(
        finding=q,
        col=col,
        header=hdrs[0],
        claims=claims,
        capture=captures,
        before=base,
        after=edit,
        result=status,
    )


if __name__ == "__main__":
    holders = [f for f in findings if f["rule"] == "borrow_holder_rustc_mismatch"]
    closures = [
        q
        for q in holders
        if "the closure" in q["sentence"] or "the async block" in q["sentence"]
    ]
    swaps = [q for q in holders if q not in closures]
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        answers = list(pool.map(ask, closures))
    counts = Counter(a["result"] for a in answers)
    counts["other holders"] = len(swaps)
    (dest / "holder-replay.json.gz").write_bytes(
        gzip.compress(json.dumps(dict(answers=answers, other=swaps)).encode(), mtime=0)
    )
    print(root.name, dict(counts))
