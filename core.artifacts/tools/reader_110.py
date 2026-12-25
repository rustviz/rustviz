"""Explain reader flags using the destinations and branches in rustc's MIR.

Usage: reader_110.py ROUND OUTPUT [v2]
Neither reader is a dependency. Read its unmodified findings and keep one
answer per finding, even if two marks have the same sentence. Fail to make
a classification if the emitted name, places or paths cannot be recovered.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip, json, os, sys
from pathlib import Path


def reaches(blocks, a, b):
    # Use the independent dump of rustc's successors. Walk blocks including
    # the possibility of revisiting a position by a back edge. Only normal
    # execution can reach another piece of user code after this location.
    work = [tuple(a)]
    seen = set()
    while work:
        at = work.pop()
        if at in seen:
            continue
        seen.add(at)
        i, j = at
        block = blocks[i]
        if block["cleanup"]:
            continue
        if i == b[0] and j <= b[1]:
            return True
        work.extend(map(tuple, block["targets"]))
    return False


def reasons(m):
    for b, mark in m["reason"]["parts"]:
        for r in mark["causes"]:
            yield b, r


def place(m):
    return (
        (m.get("on") or {}).get("Column", {}) if isinstance(m.get("on"), dict) else {}
    )


def move_path(raw, loc, src, dst):
    # Follow a consuming operand backwards, through moves between
    # temporaries. Stop at the first definition or kill on each path.
    # A hit is an actual route, not a claim about all incoming routes.
    events = defaultdict(list)
    pred = defaultdict(list)
    for e in raw["events"]:
        events[tuple(e["at"])].append(e)
    for b in raw["blocks"]:
        if b["cleanup"]:
            continue
        for p in b["targets"]:
            pred[tuple(p)].append(tuple(b["end"]))
    work = [(tuple(loc), dst, [])]
    seen = set()
    while work:
        pos, place, path = work.pop()
        key = pos, json.dumps(place, sort_keys=True)
        if key in seen:
            continue
        seen.add(key)
        ops = events[pos]
        writes = [
            e
            for e in ops
            if e["k"] in ("Assignment", "CallResult", "Parameter")
            and e["place"] == place
        ]
        if writes:
            direct = [e for e in ops if e["k"] in ("Copy", "Move")]
            if (
                len(writes) != 1
                or writes[0].get("op") != "Use"
                or len(direct) != 1
                or direct[0]["k"] != "Move"
            ):
                continue
            read = direct[0]["place"]
            path = path + [[pos, read, place]]
            if read == src:
                if reaches(raw["blocks"], [0, 0], pos):
                    return path[::-1]
                continue
            # Don't reason through pointer aliases, tuple construction
            # or extraction in this check.
            if read["projection"]:
                continue
            place = read
        elif not path:
            continue
        elif any(
            e["k"]
            in ("ScopeEnd", "DropSite", "Move", "Assignment", "CallResult", "Parameter")
            and (e.get("place") or {}).get("local") == place["local"]
            for e in ops
        ):
            continue
        ix, n = pos
        prev = [(ix, n - 1)] if n else pred[pos]
        work.extend((p, place, path) for p in prev)


def transfer(q, m, raw, w):
    # For a receipt the subject is the source. Require the *particular*
    # sentence cited by the reader, not merely another on that dot.
    for b, r in reasons(m):
        c = place(m)
        if b != c.get("body"):
            continue
        event = r["data"].get("Event")
        if not event:
            continue
        receipt = event["what"].get("Store", {}).get("Moved")
        if not receipt:
            continue
        src, dst = receipt["from"], receipt["what"]
        if dst.get("place") not in c["places"] or dst["text"] != c["label"]:
            continue
        if not src.get("place"):
            continue
        verb = "may move" if event["may"] else "moves"
        text = src["text"] + " " + verb + " into " + dst["text"] + "."
        if text not in q["sentence"] or not q["why"].endswith(" ('" + text + "')."):
            continue
        loc = w[b]["locations"][r["at"]]
        path = move_path(raw[b], loc, src["place"], dst["place"])
        if path:
            return dict(
                proof=(
                    "MIR operand and store"
                    if len(path) == 1
                    else "MIR moves via locals"
                ),
                body=b,
                source=src["place"],
                destination=dst["place"],
                path=path,
            )


def exit_and_continuation(q, m, raw, w, dots):
    # A certain exit on a return expression shouldn't invalidate a line
    # on the continuing path of its condition. Require reaching both from
    # entry, and separation in raw MIR, not the list of arms on the mark.
    col = place(m)
    b = col.get("body")
    if b is None:
        return
    tests = [r["at"] for b2, r in reasons(m) if b2 == b]
    if not tests:
        return
    starts = [w[b]["locations"][t] for t in sorted(set(tests))]
    exits = []
    for k, other in dots.get((col["hash"], m["rows"][0]), []):
        for body, r in reasons(other):
            event = r["data"].get("Event")
            if b != body or not event or "Leaves" not in event["what"]:
                continue
            if event["may"] or event["when"] is not None:
                continue
            if r.get("jump") is None:
                return
            origin = w[b]["locations"][r["jump"]]
            end = w[b]["locations"][r["at"]]
            exits.append([k, origin, end])
    if not exits:
        return
    blocks = raw[b]["blocks"]
    if not all(reaches(blocks, [0, 0], s) for s in starts):
        return
    for k, j, e in exits:
        if not reaches(blocks, [0, 0], j) or not reaches(blocks, j, e):
            return
        if any(reaches(blocks, j, s) for s in starts):
            return
    return dict(
        proof="exit cannot reach this continuation",
        body=b,
        exits=exits,
        continuations=starts,
    )


def page(arg):
    path, flags = arg
    c = json.load(gzip.open(path))["checks"]
    raw = {x["body"]: x for x in c["rustc"]}
    w = {x["body"]: x for x in c["witnesses"]}
    marks = c["marks"]
    ink = {k: marks["list"][i] for k, i in marks["elements"]}
    dots = defaultdict(list)
    for k, m in ink.items():
        if m["kind"] == "Dot" and place(m):
            dots[place(m)["hash"], m["rows"][0]].append((k, m))
    out = []
    for index, q in flags:
        m = ink.get(q["mark"])
        proof = None
        if m:
            if q["rule"] == "agree_column_subject":
                proof = transfer(q, m, raw, w)
            elif q["rule"] == "story_after_scope_end":
                proof = exit_and_continuation(q, m, raw, w, dots)
        out.append(dict(index=index, flag=q, answer=proof))
    return out


def run(root, dest, second):
    reader = "reader2" if second else "reader"
    qs = defaultdict(list)
    for i, line in enumerate(
        (root / (reader + "-findings.jsonl")).read_text().splitlines(), 1
    ):
        q = json.loads(line)
        if q["rule"] in ("story_after_scope_end", "agree_column_subject"):
            qs[root / "pages" / (q["program"] + ".json.gz")].append((i, q))
    rows = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for more in pool.map(page, qs.items(), chunksize=4):
            rows.extend(more)
    assert len(rows) == sum(map(len, qs.values()))
    c = Counter()
    programs = defaultdict(set)
    buf = []
    for row in sorted(rows, key=lambda x: x["index"]):
        q = row["flag"]
        label = q["rule"] + " / " + (row["answer"] or dict(proof="open"))["proof"]
        c[label] += 1
        programs[label].add(q["program"])
        buf.append(json.dumps(row, ensure_ascii=False) + "\n")
    result = {k: [n, len(programs[k])] for k, n in sorted(c.items())}
    dest.mkdir(exist_ok=True, parents=True)
    (dest / (reader + "-receipts.json")).write_text(json.dumps(result, indent=2) + "\n")
    (dest / (reader + "-receipts.jsonl.gz")).write_bytes(
        gzip.compress("".join(buf).encode(), mtime=0)
    )
    print(reader, result)


if __name__ == "__main__":
    run(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:] == ["v2"])
