"""Compare each round to its predecessor on all four fixed yardsticks."""

import gzip, json, sys
from collections import Counter, defaultdict
from pathlib import Path

prior, current, structure, out = map(Path, sys.argv[1:5])
out.mkdir(parents=True, exist_ok=True)


def read(root, stem):
    return json.loads((root / (stem + ".json")).read_bytes())


def grade(root):
    final = read(root, "review6")
    original = read(root, "truth-all")["questions_programs"]
    assert final["raw"] == original["contradicted"]
    counts = final["cases"]
    return dict(
        questions=original,
        raw=final["raw"],
        matched=final["matched"],
        frozen=final["frozen"],
        repaired=counts["review"],
        both=counts.get("wrong on both sides", [0, 0]),
        controls=sum(a for a, b in final["planted"].values()),
        groups=read(root, "instruction-proof")["cases"],
        proofs=counts,
    )


def disputed(root):
    counts = defaultdict(Counter)
    records = {}
    with (root / "review6.jsonl").open() as rows, (root / "trace.jsonl").open() as trace:
        for r, t in zip(rows, trace, strict=True):
            typ, g, k, mid, kind, form, q, why, proof = json.loads(r)
            if typ != "review":
                continue
            z = json.loads(t)
            key = k, mid, kind, form, q, why, z["text"]
            counts[g][key] += 1
            records[g, key] = [k, mid, z["text"], why, kind, form, q, proof]
    return counts, records


def changes(old, new):
    a, left = disputed(old)
    b, right = disputed(new)
    diff = {}
    output = {}
    for g in sorted(set(a) | set(b)):
        plus = b[g] - a[g]
        minus = a[g] - b[g]
        names = lambda c: [c.total(), len({key[0] for key in c})]
        diff[g] = dict(before=names(a[g]), after=names(b[g]), out=names(minus), added=names(plus))
        output[g] = dict(
            out=[left[g, key] for key in minus.elements()],
            added=[right[g, key] for key in plus.elements()],
        )
        if a[g] != b[g]:
            print(g, a[g].total(), "->", b[g].total(), "-", minus.total(), "+", plus.total())
    (out / "disputes.json.gz").write_bytes(
        gzip.compress(json.dumps(output, ensure_ascii=False).encode(), mtime=0)
    )
    return diff


def compact(value):
    if isinstance(value, dict):
        return {
            k: compact(v)
            for k, v in value.items()
            if k not in ("examples", "witnesses", "proofs")
        }
    return value


a, b = grade(prior), grade(current)
for field in ("raw", "matched", "frozen", "repaired", "both", "controls"):
    print(field, a[field], "->", b[field])
data = dict(
    before=prior.name, after=current.name, original=a, now=b, changes=changes(prior, current)
)
assert sum(z["after"][0] for z in data["changes"].values()) == b["repaired"][0]
data["audit"] = {
    key: compact(read(current, key))
    for key in [
        "summary",
        "svg",
        "geometry-trials",
        "written",
        "edges",
        "origins",
        "drop-paths",
        "guard-alias",
        "positive-probes",
        "strand-paths",
        "visible-temps",
        "claim-changes",
    ]
}
data["structure"] = {
    key: compact(read(structure, key))
    for key in ["structure", "exact", "subjects", "limits-at-gaps"]
}
(out / "results.json").write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
