"""Prove that the claim-reader schema repair left every drawing intact.

Check every leaf of both documents. Apart from adding the printed caller
on an explicit destination and distinguishing a returned copy from a nested
claim, neither a value nor a key may differ.
Usage: returned_claims.py BEFORE AFTER OUTPUT
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys


def compare(a, b, prefix, count):
    if a == b:
        return
    if a == "Caller" and b == {"Caller": {"text": "the caller"}}:
        assert prefix[-1] in ("to", "value"), prefix
        count[prefix[0] + " / displayed receiver"] += 1
        return
    assert type(a) == type(b), prefix
    if type(a) == list:
        assert len(a) == len(b), prefix
        for i, (x, y) in enumerate(zip(a, b)):
            compare(x, y, prefix + [i], count)
    elif type(a) == dict:
        if "caller" in a and a["caller"] is True and a.keys() != b.keys():
            assert prefix[-1] == "CopiedTo" and b["to_caller"] is True, prefix
            assert a["to"] == {"text": "the caller"}
            count[prefix[0] + " / flag on copy"] += 1
            a = dict(a)
            a["to_caller"] = a.pop("caller")
        assert a.keys() == b.keys(), (prefix, a.keys() - b.keys(), b.keys() - a.keys())
        for key in a:
            compare(a[key], b[key], prefix + [key], count)
    else:
        raise AssertionError((prefix, str(a)[:80], str(b)[:80]))


def page(args):
    k, a, b = args
    before, after = [
        json.load(gzip.open(root / "pages" / (k + ".json.gz"))) for root in (a, b)
    ]
    for label in ("code_panel", "timeline_panel", "height"):
        assert before[label] == after[label], (k, label)
    n = Counter()
    try:
        compare(before, after, [], n)
    except AssertionError as error:
        raise AssertionError((k, error))
    return k, n


if __name__ == "__main__":
    before, after, out = map(Path, sys.argv[1:])
    cases = json.loads((before / "sources.json").read_text())
    assert cases == json.loads((after / "sources.json").read_text())
    counts = Counter()
    programs = Counter()
    changed = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, c in pool.map(
            page, [(k, before, after) for k in sorted(cases)], chunksize=8
        ):
            counts += c
            programs.update(c.keys())
            if c:
                changed[k] = c
    report = dict(
        before=before.name,
        after=after.name,
        identical_panels=len(cases),
        changed_documents=len(changed),
        changes={k: [v, programs[k]] for k, v in counts.items()},
    )
    out.mkdir(exist_ok=True, parents=True)
    (out / "return-destinations.json").write_text(json.dumps(report, indent=2) + "\n")
    (out / "return-destinations.json.gz").write_bytes(
        gzip.compress(json.dumps(changed).encode(), mtime=0)
    )
    print(report)
