"""Match each call loan to ordinary successors of its actual MIR terminators.

The call accepting the operand and the last call for which the loan is
needed can differ. In particular formatting can finish at panic_fmt.
A path ending in unwind is not a return to the caller.
"""

import argparse, os, json, gzip
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path


def continues(blocks, loc):
    """Use the unfiltered terminator targets and the cleanup designation."""
    b = blocks[loc[0]]
    return b["end"] == loc and any(not blocks[t[0]]["cleanup"] for t in b["targets"])


def summary(blocks, loc):
    b = blocks[loc[0]]
    return dict(
        loc=loc,
        callee=b.get("callee"),
        ends=b["end"] == loc,
        diverges=b["diverges"],
        continues=continues(blocks, loc),
        targets=[(t, blocks[t[0]]["cleanup"]) for t in b["targets"]],
    )


def inspect(path):
    p = json.load(gzip.open(path))
    c = p["checks"]
    count = Counter()
    rows = []
    bodies = {}
    for b in c["rustc"]:
        blocks = {x["end"][0]: x for x in b["blocks"]}
        bodies[b["body"]] = (b["name"], blocks)
    places = {}
    for w in c["witnesses"]:
        ends = defaultdict(list)
        for q in w["releases"]:
            ends[q["loan"]].append((q["from"], q["step"]))
        places[w["body"]] = (w["locations"], ends, dict(w["issues"]), w["reborrowed"])
    active = set()
    faults = set()
    for mid, i in c["marks"]["elements"]:
        mark = c["marks"]["list"][i]
        kind = mark["kind"]
        kind = kind if isinstance(kind, str) else next(iter(kind))
        for j, q in enumerate(p["claims"].get(mid, ())):
            cl = q["claim"]
            if not isinstance(cl, dict) or "BorrowMade" not in cl:
                continue
            claim = cl["BorrowMade"]
            only = claim["then"] == "OnlyHere"
            terminal = claim["then"] == "NoReturn"
            if terminal:
                count[kind + " terminal"] += 1
            if "Call" not in claim["by"] and not only:
                continue
            count[kind + " claim"] += 1
            if only:
                count[kind + " until claim"] += 1
            evidence = []
            for a, z in c["steps"][str(i)][j]:
                body, part = mark["reason"]["parts"][a]
                r = part["causes"][z]
                tip = (
                    r["data"]
                    .get("Event", {})
                    .get("what", {})
                    .get("Transfer", {})
                    .get("Lend")
                )
                if not tip:
                    continue
                loc, ends, issues, handed = places[body]
                name, blocks = bodies[body]
                call = tip["to"]["at"]
                loan = tip["from"]["value"].get("loan")
                if loan is None:
                    count[kind + " without BorrowIndex"] += 1
                    start = r["fact"].get("Access", {}).get("at", r["at"])
                    initial = issues.get(start)
                    loan = handed.get(str(initial), {}).get("loan", initial)
                if not isinstance(call, dict) or "Call" not in call:
                    count[kind + " other tip"] += 1
                    continue
                n = call["Call"]
                dest = summary(blocks, loc[n])
                final = [
                    dict(summary(blocks, loc[u]), step=step) for u, step in ends[loan]
                ]
                needs_return = (
                    dest["continues"] and final and all(f["continues"] for f in final)
                )
                problem = (
                    "direct"
                    if not dest["continues"]
                    else (
                        "end"
                        if final and not needs_return
                        else "missing" if not final else None
                    )
                )
                evidence.append(
                    dict(
                        body=body,
                        function=name,
                        loan=loan,
                        operand=loc[r["at"]],
                        dest=dest,
                        final=final,
                        problem=problem,
                        piece=r.get("piece"),
                    )
                )
                key = (body, loan, n)
                active.add(key)
                if only and problem:
                    faults.add(key)
                if terminal:
                    assert problem in ("direct", "end"), (path, mid, evidence)
                    assert dest["diverges"] or any(f["diverges"] for f in final)
                    assert final and all(f["ends"] for f in final)
                    count["added return phrase caught"] += 1
                if only and not problem:
                    for category, at in [("receiver", loc[n])] + [
                        ("last", f["loc"]) for f in final
                    ]:
                        assert continues(blocks, at)
                        block = blocks[at[0]]
                        unwind = [
                            t for t in block["targets"] if blocks[t[0]]["cleanup"]
                        ]
                        altered = {**blocks, at[0]: dict(block, targets=unwind)}
                        assert not continues(altered, at)
                        count[category + " removed continuation caught"] += 1
            problem = (
                next((e["problem"] for e in evidence if e["problem"]), None)
                if evidence
                else "untraced"
            )
            if terminal:
                assert evidence, mid
            if problem:
                count[kind + " " + ("until" if only else "short") + " " + problem] += 1
                if only:
                    count["until without proof"] += 1
                rows.append(
                    dict(mid=mid, index=j, claim=q, problem=problem, evidence=evidence)
                )
    count["call loans"] = len(active)
    count["loans without proof"] = len(faults)
    return count, rows


def run(d):
    sources = json.load(open(d / "sources.json"))
    cases = {}
    stats = Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for key, (count, rs) in zip(
            sources,
            pool.map(
                inspect, (d / "pages" / (k + ".json.gz") for k in sources), chunksize=7
            ),
            strict=True,
        ):
            stats.update(count)
            if rs:
                cases[key] = rs
    (d / "call-returns.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(d, len(cases), dict(stats), flush=True)
    return stats["until without proof"]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--baseline", action="store_true")
    cli.add_argument("directories", nargs="+", type=Path)
    args = cli.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} return promises to inspect")
