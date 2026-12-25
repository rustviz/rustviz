"""Cross-check disputed call destinations by MIR operand, location and span.

The trace selects the readers' actual questions. Mark evidence only proposes a
route. Every hand-off, including aggregates, has to appear in the separate
rustc event dump. An unrecognized operation is left undecided. No verdict or
threshold of the strict judge changes.
"""

import gzip, json, os, re, sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "judge"))
from operation_token import operators, sign

sys.path.insert(0, str(Path(__file__).resolve().parent))
from translate import evidence


def check_path(events, where, route, value, method):
    for i, n in enumerate(route):
        rows = events[tuple(where[n])]
        if not any(
            e.get("place") == value
            and e["k"] in ((method,) if i == 0 else ("Copy", "Move"))
            for e in rows
        ):
            return False
        if i + 1 < len(route):
            outputs = [
                e["place"] for e in rows if e["k"] in ("Assignment", "CallResult")
            ]
            if len(outputs) != 1:
                return False
            value = outputs[0]
    return True


def words(q):
    page = list(evidence(q["page"]))
    if q["cause"] == "dest":
        # A printed claim can have extra witnesses. The question's
        # index is in the expanded reader input, not the bullets. A
        # transfer is unchanged there except for the certainty wrapper.
        if not isinstance(q.get("translated_index"), int):
            assert not isinstance(q.get("claim"), int)
            return
        row = q["translated"][q["translated_index"]]
        if row.get("may"):
            row = dict(row, claim=row["claim"]["May"])
        assert row in page, (q["file"], q["id"], row)
        page = [row]
    for row in page:
        c = row["claim"]
        if "Moves" in c:
            v = c["Moves"]
            if "Into" in v["to"]:
                yield v["what"], "Move", v["to"]["Into"]
        if "CopiedTo" in c:
            v = c["CopiedTo"]
            if v["into"]:
                yield v["what"], "Copy", v["to"]["text"]


def from_column(m, what):
    column = (m.get("on") or {}).get("Column", {})
    for key in column.get("places", []):
        if what["place"] == key:
            return "same place"
        # An explicit dereference leaves the reference's column. Check
        # the complete projected operand again against MIR in check_path.
        deref = dict(key, projection=key["projection"] + ["deref"])
        if (
            what["place"] == deref
            and what["text"] == "what " + column["label"] + " points to"
        ):
            return "one dereference"
    return None


def prove(q, data, source):
    m = data["marks"]["list"][dict(data["marks"]["elements"])[q["id"]]]
    for what, method, dest in words(q):
        if "place" not in what:
            continue
        if q["cause"] != "dest" and (
            m["to"] != {"Function": dest} or not from_column(m, what)
        ):
            continue
        for body, bundle in (m.get("reason") or {}).get("parts", []):
            for r in bundle["causes"]:
                x = (
                    r["data"]
                    .get("Event", {})
                    .get("what", {})
                    .get("Transfer", {})
                    .get("Give", {})
                )
                if (
                    x.get("method") != method
                    or x["from"]["value"] != what
                    or x["to"]["value"] != {"Into": dest}
                ):
                    continue
                if "Call" not in x["to"]["at"] or "Access" not in r["fact"]:
                    continue
                src = r["fact"]["Access"]["at"]
                stop = x["to"]["at"]["Call"]
                raw = next(b for b in data["rustc"] if b["body"] == body)
                table = next(w for w in data["witnesses"] if w["body"] == body)
                loc = table["locations"]
                at = loc[stop]
                bb = raw["blocks"][at[0]]
                if bb["end"] != at:
                    continue
                site = raw["sites"]["bb%d[%d]" % tuple(at)]
                if dest != sign(bb, site, source):
                    continue
                events = defaultdict(list)
                for item in raw["events"]:
                    events[tuple(item["at"])].append(item)
                paths = (
                    [[src]]
                    if src == stop
                    else (p for p in table["routes"] if p[0] == src and p[-1] == stop)
                )
                for path in paths:
                    if check_path(events, loc, path, what["place"], method):
                        # Two negative controls at the point of comparison.
                        assert sign(bb, site, source) != "different_operator"
                        assert not check_path(
                            events, loc, path, dict(what["place"], local=-1), method
                        )
                        return dict(
                            body=body,
                            compiler=bb.get("callee"),
                            from_place=what["place"],
                            method=method,
                            route=[loc[i] for i in path],
                            span=site["callsite"],
                            sign=dest,
                            source_column=from_column(m, what),
                            lowering=site["lowering"],
                            macros=site.get("macros", []),
                        )
    return None


def one(pair):
    key, qs = pair
    src = (
        Path(sources[key])
        .read_bytes()
        .decode("utf-8-sig")
        .replace("\r\n", "\n")
        .encode()
    )
    d = json.load(gzip.open(root / "pages" / (key + ".json.gz")))["checks"]
    return [
        (key, q["id"], q["cause"], q["text"], q["why"], prove(q, d, src)) for q in qs
    ]


if __name__ == "__main__":
    root, out = map(Path, sys.argv[1:3])
    sources = json.load(open(root / "sources.json"))
    asks = defaultdict(list)
    for lq, lr in zip(
        (root / "trace.jsonl").open(), (root / "review6.jsonl").open(), strict=True
    ):
        row = json.loads(lr)
        if row[0] == "review" and row[6] in ("dest", "one end", "arrow"):
            q = json.loads(lq)
            if any(
                s
                in set(operators.values())
                | {"?", ".await", "..", "..=", "the call", "the loop"}
                or s.endswith("!")
                for _, _, s in words(q)
            ):
                asks[q["file"]].append(q)
    if "--sample" in sys.argv:
        keys = {
            next(
                k
                for k, qs in asks.items()
                if any(s == want for q in qs for _, _, s in words(q))
            )
            for want in ["[]", "?", "the call", "+"]
        }
        cases = [case for k in sorted(keys) for case in one((k, asks[k]))]
    else:
        import multiprocessing

        with ProcessPoolExecutor(
            int(os.environ["STEVEDORE_THREADS"]),
            mp_context=multiprocessing.get_context("fork"),
        ) as pool:
            cases = [
                case
                for group in pool.map(one, sorted(asks.items()), chunksize=8)
                for case in group
            ]
    good = [row for row in cases if row[-1]]
    checks = {
        "disputed": len(cases),
        "verified": len(good),
        "programs": len({row[0] for row in good}),
        "kind": Counter(row[2] for row in good),
        "operation": Counter(row[-1]["sign"] for row in good),
    }
    print(checks)
    print("unresolved", Counter(row[2] for row in cases if not row[-1]))
    if "--sample" not in sys.argv:
        (out / "operations.json").write_text(json.dumps(checks, indent=2) + "\n")
        (out / "operations.json.gz").write_bytes(
            gzip.compress(json.dumps(cases, ensure_ascii=False).encode(), mtime=0)
        )
