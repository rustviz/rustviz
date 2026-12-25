"""Check every reader report that a line became uncertain without a join.

Trace the mark, its slot and the preceding claim to the compiler block.
Use the raw MIR edges that the checker includes in analysis, excluding
cancellation and cleanup. Count separately those missing from the graph
of executable control flow. Keep the original reader findings.
"""

from collections import Counter, defaultdict
import gzip, json, sys
from pathlib import Path


def path(g, start, end, stop=None):
    # A shortest witness without passing through the proposed join.
    todo = [start]
    pred = {start: None}
    for a in todo:
        if a == end:
            p = []
            while a is not None:
                p.append(a)
                a = pred[a]
            return p[::-1]
        if a == stop:
            continue
        for b in sorted(g[a]):
            if b not in pred:
                pred[b] = a
                todo.append(b)


def sections(mark, part):
    # The first gap where the reader saw a changed claim has its own
    # compiler position. A joined stroke may have later positions too.
    a, b = mark["rows"]
    end = a
    state = part["causes"][0]["data"]
    for r in part["causes"]:
        x, y = r.get("interval", (a, b))
        assert end == x < y <= b and r["data"] == state, (a, b, r)
        end = y
        yield x, y, r
    assert end == b, (end, b)


def audit(page, flag):
    q = page["checks"]
    ms = q["marks"]
    index = dict(ms["elements"])
    row = ms["list"][index[flag["mark"]]]
    ((body, data),) = row["reason"]["parts"]
    upper, lower = row["rows"]
    (cause,) = [r for a, z, r in sections(row, data) if a == upper]
    (fork,) = cause["forks"]
    slot, point = cause["fact"]["Line"]
    w = next(x for x in q["witnesses"] if x["body"] == body)
    raw = next(x for x in q["rustc"] if x["body"] == body)
    here = cause["at"]
    bb = w["locations"][here][0]
    blocks = raw["blocks"]
    graph = {
        b["end"][0]: {
            t
            for t, j in b["checked_targets"]
            if not blocks[t]["cleanup"] and t != b["cancel"]
        }
        for b in blocks
    }
    # Reachable, incoming MIR edges. A compiler block can have more
    # than one analysis edge even if only one appears in the picture.
    reach = {0}
    todo = [0]
    for n in todo:
        for target in graph[n] - reach:
            reach.add(target)
            todo.append(target)
    parents = {n for n in reach if bb in graph[n]}
    assert bb in reach
    run = {
        w["locations"][a][0]
        for a, z in w["edges"]
        if w["locations"][z][0] == bb and w["locations"][z][1] == 0
    }
    before = []
    active = []
    idle = []
    for name, i in index.items():
        m = ms["list"][i]
        if not m["rows"] or not m["rows"][0] <= upper <= m["rows"][1]:
            continue
        for b, item in m["reason"]["parts"]:
            if b != body or not any("Line" in r["fact"] for r in item["causes"]):
                continue
            for a, z, r in sections(m, item):
                if not a <= upper <= z or r["fact"]["Line"][0] != slot:
                    continue
                if r["data"]["State"] == "Elsewhere":
                    if z > upper:
                        idle.append(name)
                elif "Here" in r["data"]["State"]:
                    if z > upper:
                        active.append(name)
                    if z == upper:
                        before.append([name, w["locations"][r["at"]]])
    options = [
        (i, es, extra)
        for i, (a, z, points, es, extra) in enumerate(w["cuts"])
        if a <= upper + 1 <= z and here in points
    ]
    assert len(options) == 1, (flag, options)
    gap, ways, implicit = options[0]
    # One physical branch may cross from a different predecessor.
    # Keep just the inputs at this gap, plus analysis-only choices.
    used = parents.copy()
    if "Entering" in point and w["locations"][here][1] == 0:
        direct = {
            w["locations"][w["edges"][e][0]][0]
            for e in ways
            if w["edges"][e][1] == here
        }
        used = direct | (parents - run)
    start = fork["at"]
    x, y = fork["along"]
    assert x != y
    if not fork["entering"]:
        assert {x, y} <= graph[start]
    else:
        assert start in graph[x] and start in graph[y]

    def route(first, previous):
        if first == bb and not fork["entering"]:
            return [start, bb] if previous == start else None
        tail = path(graph, first, previous, bb)
        if not tail:
            return None
        return ([] if fork["entering"] else [start]) + tail + [bb]

    proof = None
    for a in sorted(used):
        for z in sorted(used - {a}):
            left = route(x, a)
            right = route(y, z)
            if left and right:
                assert left[-2] != right[-2]
                assert all(
                    n in graph[m]
                    for chain in (left, right)
                    for m, n in zip(chain, chain[1:])
                )
                proof = [left, right]
                break
        if proof:
            break
    return dict(
        program=flag["program"],
        mark=flag["mark"],
        body=body,
        slot=slot,
        before=before,
        active=active,
        idle=idle,
        model_row=upper,
        sections=[r.get("interval", row["rows"]) for r in data["causes"]],
        point=point,
        position=w["locations"][here],
        gap=gap,
        checked=sorted(parents),
        drawn=sorted(run),
        selected=sorted(used),
        extra_analysis=implicit,
        fork=fork,
        paths=proof,
    )


def main(folder, out):
    records = []
    for line in (folder / "reader2-findings.jsonl").read_text().splitlines():
        flag = json.loads(line)
        if flag["rule"] != "story_certainty_flip":
            continue
        page = json.load(gzip.open(folder / "pages" / (flag["program"] + ".json.gz")))
        records.append(audit(page, flag))
    summary = Counter()
    for x in records:
        summary["reader"] += 1
        if len(x["sections"]) > 1:
            summary["joined line"] += 1
        summary["checked join" if len(x["selected"]) > 1 else "no join"] += 1
        summary["two distinct routes" if x["paths"] else "needs proof"] += 1
        if set(x["selected"]) - set(x["drawn"]):
            summary["analysis edge"] += 1
        if x["idle"]:
            summary["waiting stroke"] += 1
        if len(x["active"]) != 1:
            summary["multiple active"] += 1
    print(folder.name, dict(summary))
    for x in [r for r in records if not r["paths"] or r["idle"]][:6]:
        print(
            x["program"],
            x["position"],
            x["checked"],
            x["selected"],
            x["drawn"],
            x["fork"]["kind"],
            x["paths"],
            x["idle"][:1],
        )
    (out / "certainty-changes.json").write_text(
        json.dumps(dict(counts=summary, records=records), indent=2, sort_keys=True)
        + "\n"
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:3]))
