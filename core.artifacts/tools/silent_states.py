"""Start with each rustc refusal and ask if the line explains it.

The answers come from ask.py, independently of RustViz. Position and
binding identity come from a separate copy with a marker inserted. Read
the line of the original program. Its flags are evidence for diagnosing
a discrepancy, never an explanation to the reader.
"""

import gzip
import json
import os
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

BORROW = {"E0499", "E0502", "E0503", "E0505", "E0506", "E0500", "E0501", "E0524"}
ASK = {**dict.fromkeys(BORROW, "borrow"), "E0382": "move", "E0381": "uninitialized"}
TOLD = {
    "borrow": {"Borrowed", "Reserved", "Guard"},
    "move": {"MovedOut"},
    "uninitialized": {"NoValue"},
}
OPS = ["read", "mut", "move", "assign"]


def finding(family, tag):
    if tag in TOLD[family]:
        return "told"
    if any(tag in tags for tags in TOLD.values()):
        return "different reason"
    return "silent"


def prior_iterations(journal):
    # A second compilation with full diagnostic labels can distinguish
    # a move before the probe from the added move meeting itself.
    seen = set()
    for line in journal.open():
        file, row, name, op, ok, errors, stable = json.loads(line)
        if op != "move" or not stable:
            continue
        for code, msg, spans in errors:
            if code == "E0382" and any(
                r == row and "previous iteration" in (label or "")
                for r, col, label, primary in spans
            ):
                seen.add((file, row, name))
    return seen


def candidates(path, marker):
    by_position = defaultdict(list)
    same_name = defaultdict(set)
    if not path.exists() or not marker.exists():
        return by_position, same_name
    locations = {(f, row) for row, f, *_ in json.loads(marker.read_bytes())}
    lookup = {
        (f, row, name): i
        for f, row, name, i in json.loads(marker.with_suffix(".lookup").read_bytes())
    }
    for body in json.loads(path.read_bytes())["bodies"]:
        fn = body["name"]
        for a, b, slot, name, decl, point, edge, flags, sentence, strokes in body[
            "positions"
        ]:
            ident = body["bindings"].get(str(slot))
            root = name.partition(".")[0]
            for row in range(a + 1, b + 1):
                dest = row, name
                hit = same_name[dest]
                got = lookup.get((fn, row, root))
                if (fn, row) not in locations:
                    hit.add("other body")
                elif ident is None or got is None:
                    hit.add("unknown declaration")
                elif got != ident:
                    hit.add("other declaration")
                elif not sentence:
                    hit.add("empty")
                elif sentence["claim"] == "OtherPathBeside":
                    hit.add("other lane")
                else:
                    by_position[dest].append(
                        [fn, ident, a, b, slot, point, edge, flags, sentence["claim"]]
                    )
    return by_position, same_name


def settings(inventory, markers, loops):
    global run, anchors, previous
    run, anchors, previous = inventory, markers, loops


def inspect(item):
    file = item["program"]
    relative = file + ".json"
    path = run / "tables" / relative
    marker = anchors / "states" / relative
    counts = Counter(files=1)
    sites = defaultdict(set)
    exceptions = []
    if "lines" not in item:
        counts["file not asked"] += 1
        return counts, {}, exceptions
    if not path.exists():
        counts["no page"] += 1
    if not marker.exists():
        counts["marker failed"] += 1
    answers, labels = candidates(path, marker)
    for number, info in item["lines"].items():
        row = int(number)
        for name, operations in info["vars"].items():
            dest = row, name
            lane = answers[dest]
            if info["unreachable"]:
                where = "unreachable warning"
            elif not path.exists():
                where = "no page"
            elif not marker.exists():
                where = "marker failed"
            elif not lane:
                where = " + ".join(sorted(labels[dest])) or "no named line"
            else:
                where = "bound"
            for op, reply in operations.items():
                counts["questions"] += 1
                at = {code for code, position, *_ in reply if position == "here"}
                here = at & ASK.keys()
                status = (
                    "accepted"
                    if not reply
                    else (
                        "elsewhere"
                        if not at
                        else (
                            "other diagnostic here"
                            if not here
                            else "target diagnostic here"
                        )
                    )
                )
                counts[status] += 1
                if op == "read" and where == "bound":
                    # A read of a previously invalidated reference often
                    # points back at the conflicting *earlier* operation.
                    # A later error can instead be caused by the insertion.
                    prior = {
                        code
                        for code, pos, msg, lines in reply
                        if code in (BORROW | {"E0597", "E0716"})
                        and pos != "here"
                        and pos < row
                        and row in lines
                    }
                    if prior:
                        counts["earlier conflict"] += 1
                        for code in sorted(prior):
                            counts["earlier conflict " + code] += 1
                        tag = (
                            "readable" if any(p[-2][0] for p in lane) else "unreadable"
                        )
                        counts["earlier conflict " + tag] += 1
                        exceptions.append(
                            [file, row, name, op, "earlier", tag, lane, reply]
                        )
                    elif not reply and any(not p[-2][0] for p in lane):
                        counts["accepted read marked unavailable"] += 1
                        exceptions.append(
                            [file, row, name, op, "accepted", "unreadable", lane, reply]
                        )
                if not here:
                    continue
                counts["where " + where] += 1
                for code in sorted(here):
                    counts[code] += 1
                    if where == "bound":
                        counts["bound " + code] += 1
                for family in sorted({ASK[k] for k in here}):
                    counts["refusal " + family] += 1
                    sites["refusal " + family].add(dest)
                    if where != "bound":
                        counts[family + " " + where] += 1
                        exceptions.append(
                            [file, row, name, op, family, where, None, reply]
                        )
                        continue
                    counts[family + " bound"] += 1
                    observations = []
                    for f, ident, a, b, slot, n, edge, flags, claim in lane:
                        tag = next(iter(claim)) if isinstance(claim, dict) else claim
                        why = finding(family, tag)
                        counts[family + " piece " + why + " " + str(tag)] += 1
                        if why == "told":
                            # Keep the drawing and permissions. Silencing
                            # this explanation alone has to be detected.
                            assert finding(family, "Holds") == "silent"
                            counts["rejected missing " + family] += 1
                        observations.append(why)
                    # A second lane saying something true cannot explain
                    # away a silent line at this same binding and point.
                    outcome = max(
                        observations, key=["told", "different reason", "silent"].index
                    )
                    label = family + " " + outcome
                    counts[label] += 1
                    sites[label].add(dest)
                    if outcome == "told":
                        continue
                    counts[label + " " + op] += 1
                    for code in sorted(here):
                        if ASK[code] == family:
                            counts[label + " " + code] += 1
                    if (
                        family == "move"
                        and op == "move"
                        and (file, row, name) in previous
                    ):
                        counts[label + " previous iteration"] += 1
                    if any(p[-2][OPS.index(op)] for p in lane):
                        counts[label + " flag permits"] += 1
                    exceptions.append(
                        [file, row, name, op, family, outcome, lane, reply]
                    )
    return counts, {k: len(v) for k, v in sites.items()}, exceptions


if __name__ == "__main__":
    run, anchors, replies, reread = map(Path, sys.argv[1:])
    previous = prior_iterations(reread)
    total = Counter()
    loci = Counter()
    files = Counter()
    examples = {}
    with gzip.open(replies, "rt") as rows, ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"]),
        initializer=settings,
        initargs=(run, anchors, previous),
    ) as pool, gzip.GzipFile(run / "silent.jsonl.gz", "wb", mtime=0) as details:
        for counts, sites, missing in pool.map(
            inspect, map(json.loads, rows), chunksize=8
        ):
            total.update(counts)
            loci.update(sites)
            files.update(counts.keys())
            for event in missing:
                examples.setdefault(" ".join(event[4:6]), event)
                details.write(
                    (
                        json.dumps(event, ensure_ascii=False, separators=(",", ":"))
                        + "\n"
                    ).encode()
                )
    assert total["questions"] == sum(
        total[k]
        for k in (
            "accepted",
            "elsewhere",
            "other diagnostic here",
            "target diagnostic here",
        )
    )
    assert total["target diagnostic here"] == sum(
        v for k, v in total.items() if k.startswith("where ")
    )
    for family in TOLD:
        assert total[family + " bound"] == sum(
            total[family + " " + k] for k in ("told", "silent", "different reason")
        )
    stats = {k: [total[k], files[k]] for k in sorted(total)}
    result = dict(counts=stats, sites=dict(sorted(loci.items())), examples=examples)
    (run / "silent.json").write_text(
        json.dumps(result, ensure_ascii=False, indent=1) + "\n"
    )
    print(
        run.name,
        "questions/programs",
        stats["questions"],
        "here",
        stats.get("target diagnostic here", [0, 0]),
        "bound",
        stats.get("where bound"),
    )
    for family in TOLD:
        print(
            run.name,
            family,
            {
                k: stats.get(family + " " + k, [0, 0])
                for k in (
                    "bound",
                    "told",
                    "different reason",
                    "silent",
                    "silent previous iteration",
                    "silent flag permits",
                )
            },
            "silent sites",
            loci[family + " silent"],
        )
