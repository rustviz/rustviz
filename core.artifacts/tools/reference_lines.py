"""Check the ends of reference lines against the incoming edges of each gap.

For every field that ends while its owner's local is still live, start at
the exact MIR location and follow the independently exported rustc blocks.
Record every later read and every requirement on a drop of that value.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys


def prior_moves(raw, point, events):
    """The unwind target may also receive a live owner from an earlier call.

    Require a move of this exact owner as the last definition on every
    checked path to the gap. Visiting a shared cleanup is not evidence
    that the old value survives a move into a call.
    """
    incoming = defaultdict(list)
    for b in raw["blocks"]:
        if b["checked"]:
            for dest in b["checked_targets"]:
                incoming[tuple(dest)].append(tuple(b["end"]))
    seen = set()
    todo = [tuple(point)]
    moves = []
    while todo:
        p = todo.pop()
        if p in seen:
            continue
        seen.add(p)
        b, i = p
        prev = [(b, i - 1)] if i else incoming[p]
        if not prev:
            return []
        for before in prev:
            defs = [
                ev
                for ev in events[before]
                if ev["k"] in ("Move", "Assignment", "ScopeEnd", "Parameter")
            ]
            if not defs:
                todo.append(before)
            elif (
                len(defs) == 1
                and defs[0]["k"] == "Move"
                and not defs[0]["place"]["projection"]
            ):
                moves.append(before)
            else:
                return []
    return sorted(set(moves))


def cleanup(raw, point, field):
    root = field["local"]
    assert field["projection"] and raw["vars"][root]["needs_drop"]
    events = defaultdict(list)
    for ev in raw["events"]:
        if (ev.get("place") or {}).get("local") == root:
            events[tuple(ev["at"])].append(ev)
    seen = set()
    todo = [tuple(point)]
    evidence = []
    while todo:
        at = todo.pop()
        if at in seen:
            continue
        seen.add(at)
        stop = False
        for ev in events[at]:
            k = ev["k"]
            if k == "DropSite":
                evidence.append([at, k, ev["drop_live"], ev["drop_origins"]])
                stop = True
            elif k in ("Assignment", "ScopeEnd") and not ev["place"]["projection"]:
                evidence.append([at, k])
                stop = True
            elif k in ("Borrow", "Copy", "Move", "Read", "Address", "Inspect"):
                evidence.append([at, k, ev["place"]])
        if stop:
            continue
        b, i = at
        block = raw["blocks"][b]
        if i < block["end"][1]:
            todo.append((b, i + 1))
        else:
            todo.extend(map(tuple, block["checked_targets"]))
    return evidence, prior_moves(raw, point, events)


def one(path):
    name = path.name[:-8]
    checks = json.load(gzip.open(path))["checks"]
    raw = {b["body"]: b for b in checks["rustc"]}
    counts = Counter()
    records = []
    for w in checks["witnesses"]:
        body = w["body"]
        table = w["gap_table"]
        edges = w["edges"]
        idle = defaultdict(set)
        for s, e, live in table["idle"]:
            counts["retired edge"] += 1
            idle[s].add(e)
            assert not live
        for s, e, live, field in table["cleanup_only"]:
            assert live and e in idle[s]
            at = w["locations"][edges[e][1]]
            reasons, moves = cleanup(raw[body], at, field)
            counts["owner still live"] += 1
            for q in reasons:
                if q[1] == "DropSite":
                    counts["reaches cleanup"] += 1
                    if q[2] and q[3]:
                        if moves and raw[body]["blocks"][q[0][0]]["cleanup"]:
                            counts["unwind shared after move"] += 1
                        else:
                            counts["error drop needs origin"] += 1
                elif q[1] in ("Assignment", "ScopeEnd"):
                    counts["scope or next write"] += 1
                else:
                    counts["error read"] += 1
            if not reasons:
                counts["no future site"] += 1
            records.append([name, body, s, e, at, field, reasons, moves])
        for s, _, paths in w["joins"]:
            if s not in idle:
                continue
            cuts = {
                r: (points, set(ways))
                for lo, hi, points, ways, extra in w["cuts"]
                for r in range(lo, hi + 1)
            }
            for *_, parts in paths:
                for lo, hi, kind, at, values in parts:
                    for r in range(lo + 1, hi + 1):
                        if r not in cuts:
                            continue
                        points, ways = cuts[r]
                        if not ways or not ways <= idle[s]:
                            continue
                        counts["all inputs retired"] += 1
                        if kind == "here":
                            counts["error active after last use"] += 1
                            records.append([name, body, s, r, at, points, sorted(ways)])
    return counts, records


def main(root, dest):
    files = sorted((root / "pages").glob("*.json.gz"))
    counts = Counter()
    pages = Counter()
    records = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for c, rows in pool.map(one, files, chunksize=4):
            records.extend(rows)
            counts.update(c)
            pages.update(c.keys())
    totals = {k: [v, pages[k]] for k, v in counts.items()}
    doc = dict(pages=len(files), totals=totals)
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "reference-lines.json").write_text(
        json.dumps(doc, sort_keys=True, indent=2) + "\n"
    )
    (dest / "reference-lines.json.gz").write_bytes(
        gzip.compress(json.dumps(records, sort_keys=True).encode(), mtime=0)
    )
    print(root.name, doc)
    assert files and not any(k.startswith("error") for k in counts)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
