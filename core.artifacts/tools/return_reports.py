"""Keep every strict release report. Match marked causes to raw compiler events.

A checker that looks only at a row can find a live loan on a different
successor. For each reported mark record all raw release sites, the
outgoing edges on which the loan remains active and the choice of words.
The same diagnostic may occur more than once. Subtract as multisets.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys

before, after, dest = map(Path, sys.argv[1:])


def findings(folder):
    records = Counter()
    for line, trace in zip(
        (folder / "review6.jsonl").open(), (folder / "trace.jsonl").open(), strict=True
    ):
        v = json.loads(line)
        if v[:2] == ["review", "release of a loan"]:
            records[json.dumps(v[:8] + [json.loads(trace)["text"]])] += 1
    return records


def ends(claims, n):
    for sentence in claims:
        if not isinstance(sentence["claim"], dict):
            continue
        e = sentence["claim"].get("BorrowEnds")
        if e and n in e["loans"]:
            yield (
                (
                    "may"
                    if sentence.get("may")
                    else "branch" if e["branch"] else "last" if e["last"] else "end"
                ),
                sentence.get("when"),
            )


def scan(work):
    program, questions = work
    pages = [
        json.load(gzip.open(path / "pages" / (program + ".json.gz")))
        for path in [before, after]
    ]

    def index(c):
        return {
            (b["body"], e["loan"], tuple(e["at"]), tuple(e["successor"]))
            for b in c["rustc"]
            for e in b["events"]
            if e["k"] == "LoanEnd" and not e["imaginary"]
        }

    old, raw = [index(p["checks"]) for p in pages]
    checks = pages[1]["checks"]
    marks = checks["marks"]
    ids = dict(marks["elements"])
    tables = {w["body"]: w for w in checks["witnesses"]}
    out = []
    for change, question in questions:
        mid = question[3]
        mark = marks["list"][ids[mid]]
        causes = []
        counts = Counter()
        errors = []
        if raw != old:
            errors.append("compiler release sites changed")
        for b, part in mark["reason"]["parts"]:
            w = tables[b]
            for c in part["causes"]:
                if "End" not in c["fact"]:
                    continue
                rel = w["releases"][c["fact"]["End"]]
                n = rel["loan"]
                edge = rel["edge"]
                a, z = rel["from"], rel["to"]
                u = tuple(w["locations"][a])
                v = tuple(w["locations"][z]) if z is not None else None
                where = (b, n, u, v)
                live = [
                    i
                    for i, (s, t) in enumerate(w["edges"])
                    if s == a and n in w["active"][i]
                ]
                labels = list(ends(pages[1]["claims"].get(mid, []), n))
                if where in raw:
                    kind = "compiler end"
                elif z is None:
                    kind = "exit"
                elif rel["joined"]:
                    kind = "live join"
                else:
                    kind = "missing end"
                    errors.append(kind)
                counts[kind] += 1
                if not rel["before"] or rel["after"] or edge in live:
                    errors.append("not ending")
                if z is not None and w["edges"][edge] != [a, z]:
                    errors.append("endpoints")
                if c["way"] is not None:
                    if c["way"] != edge or c["at"] != z:
                        errors.append("mark on different edge")
                elif c["at"] != a or live:
                    errors.append("mark misses branch")
                if len(live) != rel["surviving"]:
                    errors.append("surviving count")
                if not labels:
                    errors.append("missing words for loan")
                for label, when in labels:
                    if live and label not in ("may", "branch"):
                        counts["check qualification"] += 1
                if live:
                    counts["surviving elsewhere"] += 1
                counts[
                    "first row of mark "
                    + (
                        "same as cause"
                        if mark["rows"][0] == c["row"]
                        else "different from cause"
                    )
                ] += 1
                counts["step " + rel["step"]] += 1
                causes.append(
                    dict(
                        raw=where,
                        kind=kind,
                        edge=edge,
                        loan_still_active=live,
                        labels=labels,
                        rows=[
                            w["decisions"][a][0],
                            w["decisions"][z][0] if z is not None else None,
                            c["row"],
                            mark["rows"][0],
                        ],
                    )
                )
        if not causes:
            errors.append("missing end cause")
        out.append(
            dict(
                status=change,
                report=question,
                counts=counts,
                causes=causes,
                errors=errors,
            )
        )
    return out


def main():
    old, new = map(findings, [before, after])
    jobs = defaultdict(list)
    for change, group in [("added", new - old), ("retained", new & old)]:
        for line in group.elements():
            q = json.loads(line)
            jobs[q[2]].append((change, q))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = [
            row
            for page in pool.map(scan, sorted(jobs.items()), chunksize=2)
            for row in page
        ]
    result = dict(
        previous=sum(old.values()),
        current=sum(new.values()),
        removed=sum((old - new).values()),
    )
    assert len(rows) == result["current"]
    for name in ["added", "retained"]:
        ours = [x for x in rows if x["status"] == name]
        counts = Counter()
        for x in ours:
            counts.update(x["counts"])
        result[name] = dict(
            total=len(ours),
            programs=len({x["report"][2] for x in ours}),
            point=Counter(x["report"][6] for x in ours),
            causes=counts,
            errors=Counter(e for x in ours for e in x["errors"]),
        )
    (dest / "return-reports.json").write_text(
        json.dumps(result, sort_keys=True, indent=2) + "\n"
    )
    (dest / "return-reports.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )
    print(result)
    if any(x["errors"] for x in rows):
        sys.exit(1)


if __name__ == "__main__":
    main()
