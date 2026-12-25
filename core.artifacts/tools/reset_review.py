"""Account for each changed normal MIR record and recheck the earlier hidden stores."""
from collections import Counter
from pathlib import Path
import gzip
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from replacements import census, check
from drop_census import actual, within


def run(before, after, original=None):
    a, b = map(census, [before, after])
    prior = census(original) if original else None
    sources = json.loads((after / "sources.json").read_bytes())
    assert a.keys() == b.keys() and (prior is None or prior.keys() == a.keys())
    proof = json.loads((after / "reset-proof.json").read_bytes())
    calls = json.load(gzip.open(after / "box-calls.json.gz"))
    count, records, rechecked, errors = Counter(), {}, {}, []
    for k in a:
        q = None
        for n, (x, y) in enumerate(zip(a[k], b[k], strict=True)):
            count["all"] += 1
            assert x[:6] == y[:6]
            if prior:
                assert prior[k][n][:6] == x[:6]
                if prior[k][n][6] == "missing replacement through reference":
                    if not q:
                        q = json.load(gzip.open(after / "pages" / (k + ".json.gz")))
                    hit = check(q, Path(sources[k]).read_bytes(), y)
                    rechecked.setdefault(k, []).append(hit)
                    count["hidden stores rechecked"] += 1
            if x[6] == y[6]:
                count["same status"] += 1
                continue
            if not q:
                q = json.load(gzip.open(after / "pages" / (k + ".json.gz")))
            body, bb, op, _, p = y[:5]
            t, = [t for t in q["checks"]["rustc"] if t["body"] == body]
            try:
                if op == "Box":
                    call, = [v for v in calls[k] if v["body"] == body and v["block"] == bb and v["owner"] == p]
                    assert call["replacement"]
                    at = call["origin"]
                else:
                    drop, = [v for v in t["runtime"] if not v["cleanup"] and v["runtime"][0] == bb]
                    assert actual(t, drop) == p
                    at = drop["at"]
                assert any(e["k"] == "DropSite" and e["replace"] and e["at"] == at for e in t["events"])
                reasons = [e["mark"] for e in proof["records"][k]
                           if e["body"] == body and e["source"] == at and within(e["receiver"], p)]
                assert reasons
                count[" / ".join([op, x[6], y[6]])] += 1
                records.setdefault(k, []).append([x, y, at, reasons])
            except Exception:
                import traceback
                errors.append([k, x, y, traceback.format_exc().splitlines()[-3:]])
    report = dict(counts=count, errors=errors, changes=records, original=rechecked)
    (after / "reset-review.json").write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n")
    print(after.name, count, len(errors), "errors", str(errors[:1])[:400])
    assert not errors


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
