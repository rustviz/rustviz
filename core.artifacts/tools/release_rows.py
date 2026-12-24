"""Compare both panels and the exact release instructions, not a text sample.

A deadline may change the duration in a Borrowed claim. Otherwise require
an actual call completion that moved within that call's rustc span or a
newly visible end of a reservation at the activation point. List changed
pages even if only the SVG path moved.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import json, gzip, os, sys
from pathlib import Path

before, after, target = map(Path, sys.argv[1:4])


def page(source, name):
    return json.load(gzip.open(source / "pages" / (name + ".json.gz")))


def end_marks(doc):
    result = {}
    info = doc["checks"]
    marks = info["marks"]
    for mid, i in marks["elements"]:
        m = marks["list"][i]
        for b, p in m["reason"]["parts"]:
            for r in p["causes"]:
                j = r["fact"].get("End") if isinstance(r["fact"], dict) else None
                if j is not None:
                    result.setdefault((b, j), []).append([mid, m["rows"]])
    return result


def omit_dates(x):
    if isinstance(x, list):
        return [omit_dates(v) for v in x]
    if isinstance(x, dict):
        if "Borrowed" in x:
            return dict(x, Borrowed=dict(x["Borrowed"], line=None))
        return {k: omit_dates(v) for k, v in x.items()}
    return x


def check(name, source):
    old = page(before, name)
    new = page(after, name)
    axes = [
        t
        for t in ["code_panel", "timeline_panel", "claims", "height"]
        if old[t] != new[t]
    ]
    if not axes:
        return
    causes = set()
    issues = []
    if "code_panel" in axes or "height" in axes:
        issues.append("changed source panel or height")
    program = Path(source).read_bytes()
    old_w = {w["body"]: w for w in old["checks"]["witnesses"]}
    old_raw = {b["body"]: b for b in old["checks"]["rustc"]}
    raw = {b["body"]: b for b in new["checks"]["rustc"]}
    marks = end_marks(new)
    prev = end_marks(old)
    moved = []
    added = []
    for w in new["checks"]["witnesses"]:
        b = w["body"]
        prior = old_w[b]

        def compiler(body):
            return [body["events"], body["blocks"], body["loans"], body["sites"]]

        if compiler(raw[b]) != compiler(old_raw[b]):
            issues.append(["changed compiler facts", b])
        if w["locations"] != prior["locations"] or w["edges"] != prior["edges"]:
            issues.append(["different checked graph", b])
        for n, (p, q) in enumerate(
            zip(prior["decisions"], w["decisions"], strict=True)
        ):
            if p == q:
                continue
            loc = w["locations"][n]
            data = raw[b]["blocks"][loc[0]]
            if data["end"] != loc or "call_source" not in data:
                issues.append(["different position without call", b, n, p, q])
            else:
                site = raw[b]["sites"]["bb%d[%d]" % tuple(loc)]
                span = site["callsite"]
                last = program.count(b"\n", 0, span[1]) + 1
                if not site["line"] <= q[0] <= last or p[1] != q[1]:
                    issues.append(["moved outside call or across arms", b, n, p, q])
                moved.append([b, n, span, p[0], q[0], data.get("callee")])
                causes.add("call end")
        assert len(w["releases"]) == len(prior["releases"])
        for j, release in enumerate(w["releases"]):
            old_r = prior["releases"][j]
            if any(release[k] != old_r[k] for k in ["from", "edge", "loan"]):
                issues.append(["different release", b, j])
            if (b, j) in prev and (b, j) not in marks:
                issues.append(["lost release", b, j, prev[b, j]])
            if (b, j) not in marks or (b, j) in prev:
                continue
            actual = w["locations"][release["from"]]
            loans = [
                l
                for l in raw[b]["loans"]
                if l["loan"] == release["loan"] and l.get("activate") == actual
            ]
            if len(loans) != 1 or release["step"] != "Call":
                issues.append(["new release without activation", b, j, actual])
            else:
                causes.add("activation")
            added.append([b, j, actual, marks[b, j]])
    if "claims" in axes and omit_dates(old["claims"]) == omit_dates(new["claims"]):
        causes.add("deadline only")
    if not causes:
        issues.append("unexplained page")
    return dict(
        axes=axes, causes=sorted(causes), calls=moved, activations=added, issues=issues
    )


if __name__ == "__main__":
    prev = json.load(open(before / "sources.json"))
    current = json.load(open(after / "sources.json"))
    assert set(prev) <= set(current)
    names = sorted(prev)
    assert all(prev[k] == current[k] for k in prev)
    extra = sorted(set(current) - set(prev))
    records = {}
    counts = Counter()
    reasons = Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, result in zip(
            names,
            pool.map(check, names, (current[k] for k in names), chunksize=6),
            strict=True,
        ):
            if result is None:
                continue
            records[name] = result
            counts.update(result["axes"])
            counts.update(result["causes"])
            if result["issues"]:
                counts["questions"] += 1
            reasons.update(x[0] if isinstance(x, list) else x for x in result["issues"])
    stats = dict(
        pages=len(names),
        additional=extra,
        changed=len(records),
        counts=counts,
        questions=reasons,
    )
    (target / "release-rows.json.gz").write_bytes(
        gzip.compress(json.dumps(records, sort_keys=True).encode(), mtime=0)
    )
    (target / "release-rows.json").write_text(
        json.dumps(stats, sort_keys=True, indent=2) + "\n"
    )
    print("release rows", stats)
