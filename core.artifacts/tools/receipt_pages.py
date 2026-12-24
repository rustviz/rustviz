"""Compare every caller arrow to its original instructions in the page archive.

Pass triples of folders (earlier pages, later pages, results). Require
the same code and all other events. Every earlier store must survive
with the same identity, including any way, arm, written type and source.
Independently require one SVG trigger with the proper attributes and
no additional claim for each combined arrow.
"""

from pathlib import Path
import json, os, sys, gzip
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from xml.etree import ElementTree as tree


def key(x):
    return json.dumps(x, sort_keys=True, separators=(",", ":"))


def inspect(p):
    marks = p["checks"]["marks"]
    ids = {i: m for m, i in marks["elements"]}
    svg = tree.fromstring(p["timeline_panel"])
    hits = {}
    for node in svg.iter():
        a = node.attrib
        if "data-rv-id" in a:
            hits.setdefault(a["data-rv-id"], []).append(a)
    others = Counter()
    receipts = {}
    for i, item in enumerate(marks["list"]):
        ident = ids.get(i)
        if (
            item["kind"] != "Arrow"
            or item["on"] != "Returned"
            or item["to"] != "Caller"
        ):
            others[key([item, p["claims"].get(ident)])] += 1
            continue
        assert ident is not None, (i, item)
        parts = item["reason"]["parts"]
        tags = set()
        (a,) = hits[ident]
        for body, reason in parts:
            for r in reason["causes"]:
                event = r["data"]["Event"]
                result = event["what"]["Transfer"]["Result"]
                tags.add(f'b{body}p{r["at"]}')
                k = key([body, r["fact"], r.get("jump")])
                assert k not in receipts
                receipts[k] = dict(
                    mark=ident,
                    source=[r["at"], r["way"], r["arms"], result],
                    position=item["rows"],
                    may=event["may"],
                    when=event["when"],
                    claims=p["claims"][ident],
                    svg={
                        k: v
                        for k, v in a.items()
                        if k.startswith("data-") and k != "data-rv-id"
                    },
                )
        assert set(a["data-rv-site"].split()) == tags
        assert a["data-rv-event"] == "return"
        assert item["rows"] == [int(a["data-rv-line"])] * 2
        if len(tags) > 1:
            (c,) = p["claims"][ident]
            assert not c.get("may") and not c.get("when")
    return others, receipts


def check(job):
    a, b = job
    p, q = [json.load(gzip.open(f)) for f in job]
    changed = [
        k for k in ("timeline_panel", "code_panel", "height", "claims") if p[k] != q[k]
    ]
    if not changed:
        return
    problems = []
    ordinals = []
    if "code_panel" in changed:
        problems.append("code panel")
    if "height" in changed:
        problems.append("height")
    others, was = inspect(p)
    rest, now = inspect(q)
    if others != rest:
        problems.append(
            [
                "other marks",
                list((others - rest).keys())[:2],
                list((rest - others).keys())[:2],
            ]
        )
    assert was.keys() == now.keys()
    rows = []
    grouped = {}
    for k, y in now.items():
        x = was[k]
        assert x["source"] == y["source"]
        if x == y:
            continue
        if x["mark"] != y["mark"] and dict(x, mark=y["mark"]) == y:
            # The counter is per row. A closure can have a different
            # result on the same row as the expression containing it.
            # Require that the earlier occupant has become a combined
            # result elsewhere and the surviving trigger is identical.
            prior = [i for i, occ in was.items() if occ["mark"] == y["mark"]]
            assert x["mark"] == y["mark"] + "#2"
            assert len(prior) == 1 and now[prior[0]]["position"] != y["position"]
            supply = now[prior[0]]["mark"]
            assert sum(i["mark"] == supply for i in now.values()) > 1
            assert sum(i["mark"] == y["mark"] for i in now.values()) == 1
            ordinals.append([k, x["mark"], y["mark"], prior[0], supply])
            continue
        grouped.setdefault(y["mark"], []).append(k)
        assert y["source"][-1]["from"] == "Expression"
        assert y["when"] == None and not y["may"]
        rows.append([k, x["mark"], x["may"], y["mark"]])
    totals = Counter(
        pages=1,
        before=len({v["mark"] for v in was.values()}),
        after=len({v["mark"] for v in now.values()}),
        stores=len(now),
        unchanged_with_new_number=len(ordinals),
        formerly_possible=sum(v["may"] for v in was.values()),
        now_possible=sum(v["may"] for v in now.values()),
    )
    for final in grouped:
        sources = [k for k, y in now.items() if y["mark"] == final]
        totals["grouped"] += 1
        totals["grouped_stores"] += len(sources)
        if len(sources) < 2:
            problems.append(["unexpected single", sources])
        totals[
            (
                "on one row"
                if len({tuple(was[k]["position"]) for k in sources}) == 1
                else "across rows"
            )
        ] += 1
    if not rows:
        problems.append("no changed return")
    return dict(
        name=b.name[:-8],
        changes=rows,
        ordinals=ordinals,
        totals=totals,
        errors=problems,
    )


def run(src, dest, out):
    jobs = [
        (f, dest / "pages" / f.name) for f in sorted((src / "pages").glob("*.json.gz"))
    ]
    assert jobs and all(f.is_file() for _, f in jobs)
    summary = Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        items = [q for q in pool.map(check, jobs, chunksize=7) if q]
    for record in items:
        summary.update(record["totals"])
    errors = {q["name"]: q["errors"] for q in items if q["errors"]}
    print(
        dest.name,
        "of",
        len(jobs),
        summary,
        "issues",
        len(errors),
        next(iter(errors), ""),
    )
    out.mkdir(parents=True, exist_ok=True)
    (out / "receipts.json").write_text(
        json.dumps(
            dict(total=len(jobs), changed=summary, issues=errors, programs=items),
            indent=2,
        )
        + "\n"
    )
    assert not errors


if __name__ == "__main__":
    for loc in range(1, len(sys.argv), 3):
        run(*map(Path, sys.argv[loc : loc + 3]))
