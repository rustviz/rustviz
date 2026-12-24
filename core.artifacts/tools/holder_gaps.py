"""Why does a holder's line stop and start again?

Compare the unmodified geometric reader, the compiler state at the cut,
independent MIR assignments and attempted reads inserted in copies. Answers
are kept even on paths where a read can still succeed before invalidation.
Usage: holder_gaps.py OUT PROJECTION_DIR PAGES [PAGES ...]
"""

import collections, gzip, json, os, re, subprocess, sys
from pathlib import Path


def compile_copy(path, text):
    path.write_text(text)
    result = subprocess.run(
        [
            "rustc",
            "--edition=2024",
            "--crate-name=holder",
            "--crate-type=lib",
            "--emit=metadata",
            "-Awarnings",
            "--error-format=json",
            "--out-dir",
            path.parent,
            path,
        ],
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    errors = []
    for raw in result.stderr.splitlines():
        d = json.loads(raw)
        if d["level"] != "error" or d["message"].startswith("aborting due to "):
            continue
        errors.append(
            dict(
                code=(d.get("code") or {}).get("code"),
                message=d["message"],
                labels=[
                    (s["line_start"], s["is_primary"], s["label"]) for s in d["spans"]
                ],
            )
        )
    assert bool(result.returncode) == bool(errors)
    return errors


def compare(root, case, sources, tmp):
    key = case["program"]
    d = json.load(gzip.open(root / "pages" / (key + ".json.gz")))["checks"]
    src = Path(sources[key]).read_text()
    rows = tuple(
        map(int, re.search(r"row\(s\) \[([0-9, ]+)\]", case["why"])[1].split(","))
    )
    label = case["mark"][5:].split("@")[0]
    suffix = re.search(r"@b([0-9]+)_p([0-9]+)@", case["mark"])
    owner = int(suffix[1]) if suffix else None
    report = dict(finding=case, rows=rows, evidence=[])
    for w in d["witnesses"]:
        if owner is not None and w["body"] != owner:
            continue
        raw = next(z for z in d["rustc"] if z["body"] == w["body"])
        locations = w["locations"]
        instructions = collections.defaultdict(list)
        for a in raw["events"]:
            instructions[tuple(a["at"])].append(a)
        row = lambda n: w["decisions"][n][0]
        for slot, name, column, place, stops, stores, joins in w["gap_table"]["stops"]:
            if name != label:
                continue
            matched = []
            for n, k in stores:
                for a in instructions[tuple(locations[n])]:
                    if a["k"] in ("Assignment", "CallResult") and a["place"] == k:
                        matched.append((row(n), locations[n], a["k"], k))
            blocked = sorted(
                set((loan, n) for e, pairs, _ in stops for loan, n in pairs)
            )
            detail = dict(
                body=w["body"],
                slot=slot,
                column=column,
                place=place,
                ways=[(e, w["edges"][e], pairs, loans) for e, pairs, loans in stops],
                invalidations=[
                    (
                        row(n),
                        locations[n],
                        next(a for a in raw["loans"] if a["loan"] == i),
                    )
                    for i, n in blocked
                ],
                assignments=matched,
                joins=[(row(n), locations[n], usable) for n, usable in joins],
            )
            report["evidence"].append(detail)
    assert not compile_copy(tmp / "unchanged.rs", src)
    trials = {}
    for w in d["witnesses"]:
        if owner is not None and w["body"] != owner:
            continue
        for physical in w["insertions"]:
            below = d["rows"].get(physical)
            if below is None or not rows[0] < below <= rows[-1] + 2:
                continue
            code = src.splitlines(True)
            read = f"::std::hint::black_box(&{label});"
            code.insert(int(physical) - 1, read + "\n")
            errors = compile_copy(tmp / "probe.rs", "".join(code))
            trials[physical] = dict(before=below, read=read, errors=errors)
    report["trials"] = trials
    return report


if __name__ == "__main__":
    out, projection, *pages = map(Path, sys.argv[1:])
    tmp = Path(os.environ["RUNDIR"]) / "examine-holders"
    tmp.mkdir(exist_ok=True)
    joins = {}
    for item in (projection / "inventory.jsonl").open():
        r = json.loads(item)
        n = r.get("counts", {}).get("holder.spent.join", 0)
        if n:
            joins[r["name"]] = n
    questions = {}
    for root in pages:
        sources = json.loads((root / "sources.json").read_text())
        for file in root.glob("reader*-findings.jsonl"):
            for item in file.open():
                q = json.loads(item)
                if q["rule"] != "geom_timeline_gap":
                    continue
                k = (root, q["program"], q["mark"])
                if k not in questions:
                    questions[k] = compare(root, q, sources, tmp)
    stats = collections.Counter()
    for (root, key, mark), v in questions.items():
        codes = [e["code"] for t in v["trials"].values() for e in t["errors"]]
        stats["gaps"] += 1
        stats["invalidation_and_assignment"] += int(
            any(x["invalidations"] and x["assignments"] for x in v["evidence"])
        )
        stats["refused_read"] += int(
            any(
                c in {"E0499", "E0502", "E0503", "E0505", "E0506", "E0597", "E0716"}
                for c in codes
            )
        )
        stats["accepted_read"] += int(
            any(not t["errors"] for t in v["trials"].values())
        )
        print(
            key,
            mark,
            len(v["evidence"]),
            [(len(x["assignments"]), len(x["invalidations"])) for x in v["evidence"]],
            list(v["trials"]),
            codes,
        )
    summary = dict(overrun_joins=sum(joins.values()), programs=len(joins), **stats)
    print(summary)
    (out / "holder-gaps.json").write_text(json.dumps(summary, indent=2) + "\n")
    (out / "holder-gaps.json.gz").write_bytes(
        gzip.compress(
            json.dumps(
                dict(joins=joins, cases=list(questions.values())), ensure_ascii=False
            ).encode(),
            mtime=0,
        )
    )
