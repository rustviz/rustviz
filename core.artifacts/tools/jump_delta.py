"""Locate every change of transfer on the same compiler graph."""

from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from functools import partial
import sys, os, json, gzip


def included(a, b):
    return a[0] <= b[0] <= b[1] <= a[1]


def compare(before, after, item):
    name, source = item
    a, b = [
        json.load(gzip.open(d / "pages" / (name + ".json.gz"))) for d in (before, after)
    ]
    delta = [k for k in a if k != "checks" and a[k] != b[k]]
    x, y = a["checks"], b["checks"]
    if x == y and not delta:
        return name, None
    assert x["rustc"] == y["rustc"], name
    raw = {r["body"]: r for r in x["rustc"]}
    src = Path(source).read_bytes()

    def text(s):
        return src[slice(*s)].decode().replace("\n", " ")[:120]

    records = []
    for left, w in zip(x["witnesses"], y["witnesses"], strict=True):
        for axis in ["locations", "edges", "tests", "body"]:
            assert left[axis] == w[axis], (name, axis)
        compiler = raw[w["body"]]
        for n, (old, new) in enumerate(zip(left["places"], w["places"], strict=True)):
            if (old[3], old[0] if old[3] else None) == (
                new[3],
                new[0] if new[3] else None,
            ):
                continue
            assert old[4] == new[4]
            change = "add" if not old[3] else "remove" if not new[3] else "replace"
            jump = old if not new[3] else new
            span, _, _, kind, origin = jump
            m = min(
                (i for i, t in enumerate(w["tests"]) if included(t[1], span) and t[2]),
                key=lambda i: w["tests"][i][1][1] - w["tests"][i][1][0],
                default=None,
            )
            body = compiler["name"]
            guards = []
            if m is not None:
                pat, guard = w["tests"][m][2]
                if guard:
                    guards = [
                        int(index)
                        for index, s in w["forks"]["choices"].items()
                        if s["kind"] == "Guard" and included(guard, s["source"])
                    ]
            else:
                pat = guard = None
            tr = dict(
                change=change,
                kind=kind,
                body=body,
                point=n,
                location=w["locations"][n],
                jump=span,
                expression=text(span),
                raw=origin,
                source=text(origin),
                from_row=left["decisions"][n][0],
                to_row=w["decisions"][n][0],
                was=old[2],
                now=new[2],
                arm=m,
                pattern=pat and text(pat),
                guard=guard and text(guard),
                switches=guards,
                inputs=[w["locations"][e] for e, q in w["edges"] if q == n],
            )
            records.append(tr)
    return name, dict(changed=delta, records=records)


if __name__ == "__main__":
    before, after, out = map(Path, sys.argv[1:])
    keys = json.loads((before / "sources.json").read_text())
    assert keys == json.loads((after / "sources.json").read_text())
    results = {}
    with ProcessPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, r in pool.map(
            partial(compare, before, after), keys.items(), chunksize=13
        ):
            if r:
                results[k] = r
    counts = Counter(
        (t["change"], t["kind"]) for r in results.values() for t in r["records"]
    )
    effects = Counter(tuple(r["changed"]) for r in results.values())
    print(len(keys), "pages,", len(results), "changed", counts, effects)
    out.mkdir(exist_ok=True, parents=True)
    (out / "jump-delta.json").write_text(
        json.dumps(results, sort_keys=True, indent=2) + "\n"
    )
