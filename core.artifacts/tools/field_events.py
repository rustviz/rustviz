"""Locate field-column boundaries and their MIR origins in two drawings.

Use the live SVG elements, not the number of changes to the claims. An
existing claim can move to another dot, and a new one can be added to an
existing dot. Independently require an assignment, passage or argument of
the exact field or a prefix. Check scope-end subjects against the owner's
local separately from the field. Keep unresolved endpoints and their IDs.
Usage: field_events.py PREVIOUS CURRENT OUT
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip, json, os, sys
from pathlib import Path


def prefix(base, part):
    return (
        base.get("local") == part["local"]
        and base["projection"] == part["projection"][: len(base["projection"])]
    )


def column(m):
    return (m.get("on") or {}).get("Column") if isinstance(m.get("on"), dict) else None


def data(root, k):
    p = json.load(gzip.open(root / "pages" / (k + ".json.gz")))
    c = p["checks"]
    marks = c["marks"]
    tape = defaultdict(list)
    for x in c["rustc"]:
        for e in x["events"]:
            tape[x["body"], tuple(e["at"])].append(e)
    loc = {w["body"]: w["locations"] for w in c["witnesses"]}
    by_column = defaultdict(list)
    for mid, i in marks["elements"]:
        m = marks["list"][i]
        d = column(m)
        if d and m["rows"]:
            by_column[d["hash"]].append((mid, m))
    cols = {}
    for mid, i in marks["elements"]:
        header = marks["list"][i]
        d = column(header)
        if not d or header["kind"] != "Header" or "." not in d["label"]:
            continue
        members = [
            x
            for x in d["places"]
            if x["projection"]
            and isinstance(x["projection"][-1], dict)
            and "field" in x["projection"][-1]
        ]
        if not members:
            continue
        all_ink = by_column[d["hash"]]
        dots = [(k, v) for k, v in all_ink if v["kind"] == "Dot"]
        spans = [
            v["rows"]
            for k, v in all_ink
            if isinstance(v["kind"], dict) and "Line" in v["kind"]
        ]
        rows = [r for a in spans for r in a] + [v["rows"][0] for k, v in dots]
        result = {
            "header": mid,
            "body": d["body"],
            "places": members,
            "rows": [min(rows), max(rows)] if rows else [],
            "top": [],
            "bottom": [],
            "receipts": [],
            "exits": [],
        }
        for key, m in dots:
            if m["rows"][0] == result["rows"][0]:
                result["top"].append(key)
            if m["rows"][0] == result["rows"][1]:
                result["bottom"].append(key)
            for b, mark in m["reason"]["parts"]:
                if d["body"] != b:
                    continue
                for r in mark["causes"]:
                    event = r["data"].get("Event", {}).get("what", {})
                    at = r["at"]
                    if "Leaves" in event:
                        x = event["Leaves"]
                        target = x.get("part") or x["what"]
                        pos = loc[b][at]
                        proof = [
                            e["place"]
                            for e in tape[b, tuple(pos)]
                            if e["k"] == "ScopeEnd"
                            and any(prefix(e["place"], part) for part in members)
                        ]
                        result["exits"].append(
                            dict(
                                id=key,
                                at=pos,
                                scope=x["what"].get("place"),
                                field=target.get("place"),
                                then=x["then"],
                                ends=proof,
                            )
                        )
                        continue
                    if "Transfer" in event:
                        val = next(iter(event["Transfer"].values()))
                        end = val.get("to", {}).get("at", {})
                        if not isinstance(end, dict) or "Column" not in end:
                            continue
                        _, at = end["Column"]
                    elif "Store" not in event and "Entry" not in r["fact"]:
                        continue
                    if not set(m["events"]).intersection(
                        (
                            "acquire",
                            "parameter",
                            "assign",
                            "copy",
                            "move",
                            "borrow",
                            "mutable_borrow",
                        )
                    ):
                        continue
                    pos = loc[b][at]
                    proof = [
                        [e["k"], e["place"]]
                        for e in tape[b, tuple(pos)]
                        if e["k"] in ("CallResult", "Assignment", "Parameter")
                        and any(prefix(e["place"], part) for part in members)
                    ]
                    result["receipts"].append(dict(id=key, at=pos, writes=proof))
        cols[mid] = result
    return cols


def check(inp):
    before, after, k = inp
    old = data(before, k)
    new = data(after, k)
    totals = Counter()
    changes = []
    for n, cols in [("before", old), ("after", new)]:
        for mid, c in cols.items():
            totals[n + " field columns"] += 1
            for tag in ("top", "bottom", "receipts", "exits"):
                if not c[tag]:
                    totals[n + " no " + tag] += 1
            for r in c["receipts"]:
                totals[n + " receipts"] += 1
                if not r["writes"]:
                    totals[n + " unresolved write"] += 1
            for r in c["exits"]:
                totals[n + " exits"] += 1
                if not r["ends"]:
                    totals[n + " unresolved end"] += 1
                if r["field"] not in c["places"]:
                    totals[n + " different subject"] += 1
                if not any(
                    r["scope"] and prefix(r["scope"], p) and r["scope"] != p
                    for p in c["places"]
                ):
                    totals[n + " end named part instead of owner"] += 1
    for mid in sorted(old.keys() | new.keys()):
        a = old.get(mid, {})
        b = new.get(mid, {})
        for label in ("top", "bottom", "receipts", "exits"):
            if bool(a.get(label)) != bool(b.get(label)):
                totals[("gained " if b.get(label) else "lost ") + label] += 1
        changes.append([k, mid, a, b])
    return totals, changes


if __name__ == "__main__":
    before, after, out = map(Path, sys.argv[1:])
    cases = json.loads((after / "sources.json").read_text())
    assert cases == json.loads((before / "sources.json").read_text())
    counts = Counter()
    programs = Counter()
    lines = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for report, records in pool.map(
            check, [(before, after, k) for k in sorted(cases)], chunksize=6
        ):
            counts += report
            programs.update(report.keys())
            lines.extend(json.dumps(v, ensure_ascii=False) + "\n" for v in records)
    out.mkdir(exist_ok=True, parents=True)
    stats = {k: [counts[k], programs[k]] for k in sorted(counts)}
    (out / "field-events.json").write_text(
        json.dumps(
            dict(
                before=before.name, after=after.name, programs=len(cases), counts=stats
            ),
            indent=2,
        )
        + "\n"
    )
    (out / "field-events.jsonl.gz").write_bytes(
        gzip.compress("".join(lines).encode(), mtime=0)
    )
    print(len(cases), stats)
