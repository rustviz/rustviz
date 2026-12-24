"""Compare the independent reader's disputed column subjects to compiler captures.

Read the full header, its column identity and the separate inspector's
rustc capture. Preserve the finding when any required equality fails.
This is evidence for the grammar revision, never input to the reader.
"""

import json, gzip, re, sys
from pathlib import Path
from collections import Counter

page, reader, dest = map(Path, sys.argv[1:])
sources = json.loads((page / "sources.json").read_text())
rows = []
summary = Counter()
last = None
for item in map(json.loads, gzip.open(reader / "reader2-findings.jsonl.gz")):
    rule = item["rule"]
    if rule not in ("agree_column_subject", "source_phantom_column"):
        continue
    key = item["mark"]
    if not key.startswith("hdr:"):
        summary["not a header"] += 1
        continue
    tag = item["program"]
    if tag != last:
        data = json.load(gzip.open(page / "pages" / (tag + ".json.gz")))
        last = tag
    marks = data["checks"]["marks"]
    mark = marks["list"][dict(marks["elements"])[key]]
    column = mark["on"]["Column"]
    label = column["label"]
    body = next(b for b in data["checks"]["rustc"] if b["body"] == column["body"])
    (place,) = column["places"]
    local = body["vars"][place["local"]]
    proj = place["projection"]
    ix = next(
        step["field"] for step in proj if isinstance(step, dict) and "field" in step
    )
    cap = local["captures"][ix]
    claims = [c["claim"] for c in data["claims"][key]]
    root = cap["root"]
    ident = (
        Path(sources[tag])
        .read_text(encoding="utf-8-sig")
        .split("\n")[cap["source"]["line"] - 1]
    )
    checks = dict(
        closure=body["kind"] == "Closure",
        argument=local["arg"] and place["local"] == 1,
        source=root in ident,
        root=root in label,
        through_reference="deref" in proj,
    )
    if rule == "agree_column_subject":
        targets = [
            c["Declared"]["rule"]["BehindReference"]["target"]
            for c in claims
            if isinstance(c, dict)
            and "Declared" in c
            and "BehindReference" in c["Declared"]["rule"]
            and c["Declared"]["what"]["text"] == "the closure"
        ]
        checks.update(
            typed=any(t.get("place") == place for t in targets),
            grammar="can't be moved out through the closure." in item["sentence"],
        )
        category = "through the closure"
    else:
        written = root
        for part in cap["path"]:
            written = {
                "box": f"the value inside {written}",
                "deref": f"what {written} points to",
            }[part]
        if cap["path"] == ["deref", "deref"]:
            written = f"what {root} transitively points to"
        checks["projection"] = written == label
        category = "box" if cap["path"] == ["box"] else "dereference"
    summary[category] += 1
    for k, v in checks.items():
        if not v:
            summary["failed " + k] += 1
    rows.append(
        dict(
            program=tag,
            mark=key,
            category=category,
            label=label,
            field=ix,
            compiler=cap,
            source=ident,
            column=column,
            claim=claims,
            finding=item,
            checks=checks,
        )
    )
print(summary)
for row in [r for r in rows if not all(r["checks"].values())][:5]:
    print(
        row["program"],
        row["label"],
        row["compiler"]["place"],
        row["source"],
        row["checks"],
    )
dest.mkdir(parents=True, exist_ok=True)
(dest / "header-evidence.json.gz").write_bytes(
    gzip.compress(json.dumps(rows, ensure_ascii=False).encode(), mtime=0)
)
(dest / "headers.json").write_text(json.dumps(summary, indent=2) + "\n")
assert all(all(r["checks"].values()) for r in rows)
