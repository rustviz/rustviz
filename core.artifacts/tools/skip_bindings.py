"""Which marks and colored source words still belong to a skipped binding?"""

from collections import Counter
import argparse, gzip, json
from pathlib import Path
import xml.etree.ElementTree as ET


def roots(checks):
    # The separate compiler inventory identifies the binding from its
    # lint root and enclosing HIR pattern. For two lets on one line it
    # records both. Keep the last statement before the marker.
    groups = {}
    for b in checks["rustc"]:
        for i, var in enumerate(b["vars"]):
            if "skip" in var:
                groups.setdefault(var["skip"], []).append((b["body"], i, var))
    skipped, names = {}, {}
    for row, bindings in groups.items():
        pattern = max(var["pattern"]["span"] for _, _, var in bindings)
        for body, i, var in bindings:
            if var["pattern"]["span"] != pattern:
                continue
            span = var["source"]["span"]
            label = [d["name"] for d in var.get("names", [])]
            skipped[body, i, None] = [row, label, span]
            names[tuple(span)] = [row, label, span]
    for b in checks["rustc"]:
        for i, var in enumerate(b["vars"]):
            for j, cap in enumerate(var.get("captures", [])):
                span = cap["source"]["span"]
                for (lo, hi), why in names.items():
                    if lo <= span[0] and span[1] <= hi and cap["root"] in why[1]:
                        skipped[b["body"], i, j] = why
    return skipped


def endpoint(m, skip):
    for e in ["on", "to"]:
        if not isinstance(m.get(e), dict) or "Column" not in m[e]:
            continue
        col = m[e]["Column"]
        for v in col["places"]:
            key = (col["body"], v["local"], None)
            if key not in skip:
                field = next(
                    (
                        p["field"]
                        for p in v["projection"]
                        if isinstance(p, dict) and "field" in p
                    ),
                    None,
                )
                key = (key[0], key[1], field)
            if key in skip:
                return key, col


def page(p):
    checks = p["checks"]
    skip = roots(checks)
    stats = Counter()
    counts = Counter()
    colors = Counter()
    for element in ET.fromstring(p["code_panel"]).iter():
        if n := element.get("data-hash"):
            colors[int(n)] += 1
    visible = []
    for m in checks["marks"]["list"]:
        if match := endpoint(m, skip):
            key, col = match
            kind = m["kind"]
            k = kind if isinstance(kind, str) else next(iter(kind))
            counts[k] += 1
            if k == "Header":
                counts["colors"] += colors[col["hash"]]
                visible.append([key, col["label"], colors[col["hash"]]])
    stats["pages"] = bool(skip)
    stats["bindings"] = sum(root[2] is None for root in skip)
    stats["captures"] = len(skip) - stats["bindings"]
    stats["marked lets"] = len({x[0] for x in skip.values()})
    stats["omissions"] = checks.get("hidden", {}).get("Skipped", 0)
    return stats, counts, dict(roots=list(skip.items()), visible=visible, marks=counts)


def run(d, baseline):
    stats, errors = Counter(), Counter()
    rows = {}
    for k, f in json.loads((d / "sources.json").read_text()).items():
        src = Path(f).read_text()
        if "rustviz" not in src:
            continue
        p = json.load(gzip.open(d / "pages" / (k + ".json.gz")))
        if not p.get("checks"):
            continue
        stat, err, row = page(p)
        if stat["pages"] or stat["omissions"]:
            rows[k] = row
            stats.update(stat)
            errors.update(err)
    pairs = d / "mark-pairs.jsonl.gz"
    if pairs.is_file() and not baseline:
        for k, changes in map(json.loads, gzip.open(pairs)):
            row = rows.get(k)
            if not row:
                errors["unrelated page"] += 1
                continue
            skip = dict((tuple(key), value) for key, value in row["roots"])
            for l, x, r, y in changes:
                if x and not y:
                    stats["removed"] += 1
                    if not endpoint(x[0], skip):
                        errors["visible removed"] += 1
                        row.setdefault("lost", []).append(l)
                elif x and y and (x[1] != y[1] or x[2] != y[2]):
                    errors["changed claims or labels"] += 1
                    row.setdefault("changed", []).append([l, r])
    (d / "skips.json").write_text(
        json.dumps(
            dict(stats=stats, errors=errors, cases=rows), indent=1, ensure_ascii=False
        )
        + "\n"
    )
    print(d.name, stats, errors)
    return sum(errors.values())


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directories", nargs="+", type=Path)
    cli.add_argument("--baseline", action="store_true")
    args = cli.parse_args()
    total = sum(run(d, args.baseline) for d in args.directories)
    if total and not args.baseline:
        raise SystemExit(f"{total} marks and colors to inspect")
