"""For every strict-review addition and removal, localize the edit.

Use the complete intermediate pages of arm_changes.py. Compare only the
named mark, its words and typed causes. Inspect the coordinates and role
of each individual endpoint, including marks with several causes. Keep
the full strict reports, including those on otherwise unchanged marks.
"""

import gzip, json, sys, os
from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor

folder, out, base = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
changes = json.loads((out / "arm-changes.json").read_bytes())
stages = changes["order"]
raw = json.load(gzip.open(out / "disputes.json.gz"))


def tag(c):
    return c if isinstance(c, str) else next(iter(c))


def markers(version):
    marks = version["checks"]["marks"]
    return {k: marks["list"][j] for k, j in marks["elements"]}


def one(pair):
    file, jobs = pair
    key = base + "__" + file
    out = []
    pages = []
    for i, stage in enumerate(stages):
        p = folder / str(i) / "pages" / (key + ".json.gz")
        if not p.is_file():
            raise FileNotFoundError(str(p))
        v = json.load(gzip.open(p))
        pages.append((v["claims"], markers(v)))
    for kind, direction, row in jobs:
        mid = row[1].replace(chr(57344), "")

        def find(page):
            claims, ids = page
            return (claims.get(mid), ids.get(mid))

        history = list(map(find, pages))
        pos = 0 if direction == "out" else -1
        a, b = history[pos]
        assert b, (file, mid, kind)
        causes = [
            (owner, c) for owner, part in b["reason"]["parts"] for c in part["causes"]
        ]
        sites = [[n, c["fact"], c["row"], c.get("way")] for n, c in causes]
        tags = sorted(set(tag(c["fact"]) for n, c in causes))
        trace = [
            stages[i]
            for i in range(1, len(history))
            if history[i][0] != history[i - 1][0]
            or bool(history[i][1]) != bool(history[i - 1][1])
        ]
        detail = [
            stages[i] for i in range(1, len(history)) if history[i] != history[i - 1]
        ]
        blame = trace[-1 if direction == "added" else 0] if trace else "same claim"
        role = tag(b["kind"])
        if "End" in tags:
            if b["kind"] == "Arrow":
                role = "arrow"
            elif any(
                c["data"]
                .get("Event", {})
                .get("what", {})
                .get("Transfer", {})
                .get("Back", {})
                .get("from", {})
                .get("at", {})
                .get("Column", [None])[0]
                in {p["local"] for p in b["on"].get("Column", {}).get("places", ())}
                for n, c in causes
                if tag(c["fact"]) == "End"
            ):
                role = "holder"
            else:
                role = "lender"
        out.append(
            dict(
                category=kind,
                direction=direction,
                report=row,
                edit=blame,
                changes=trace,
                other=detail,
                sites=sites,
                role=role,
                types=tags,
            )
        )
    return out


def main():
    jobs = defaultdict(list)
    for k, q in raw.items():
        for direction, rows in q.items():
            for r in rows:
                jobs[r[0]].append((k, direction, r))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = [
            x for job in pool.map(one, sorted(jobs.items()), chunksize=2) for x in job
        ]
    result = {}
    for direction in ("out", "added"):
        chosen = [x for x in rows if x["direction"] == direction]
        by_kind = {}
        for kind in sorted(raw):
            cases = [x for x in chosen if x["category"] == kind]
            if not cases:
                continue
            by_kind[kind] = dict(
                count=len(cases),
                steps=Counter(x["edit"] for x in cases),
                roles=Counter(x["role"] for x in cases),
                problems=Counter(x["report"][6] for x in cases),
            )
        result[direction] = dict(
            total=len(chosen),
            programs=len({x["report"][0] for x in chosen}),
            by_category=by_kind,
            edits=Counter(x["edit"] for x in chosen),
        )
        print(direction, result[direction]["total"], result[direction]["edits"])
    (out / "arm-differences.json").write_text(
        json.dumps(result, sort_keys=True, indent=2) + "\n"
    )
    (out / "arm-differences.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )


if __name__ == "__main__":
    main()
