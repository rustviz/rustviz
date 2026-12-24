"""Check reader reports of a live stroke after a move or scope exit.

Take marks only to locate the two observations. Rebuild reachability on the
independently extracted MIR, including the borrow checker's imaginary paths.
Record every pairing, including cases in which a dot or a stroke has several
causes. Disconnection has to hold for *all* these pairs.
"""

from collections import Counter, defaultdict, deque
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path
import gzip, json, re, sys, os


def cases(d):
    for line in (d / "reader-findings.jsonl").read_text().splitlines():
        item = json.loads(line)
        if item["rule"] in ("story_after_scope_end", "story_after_move_still_alive"):
            yield item


def graph(raw):
    nodes = {}
    for i, b in enumerate(raw["blocks"]):
        if not b["checked"]:
            continue
        assert i == b["end"][0]
        for j in range(b["end"][1]):
            nodes[i, j] = [(i, j + 1)]
        nodes[tuple(b["end"])] = [
            tuple(n) for n in b["checked_targets"] if raw["blocks"][n[0]]["checked"]
        ]

    @lru_cache(None)
    def without(point):
        # A back edge enters a block through which *every* path to
        # its tail passes. Removing the head disconnects the tail.
        seen = set()
        todo = [(0, 0)]
        while todo:
            a = todo.pop()
            if a == point or a in seen:
                continue
            seen.add(a)
            todo.extend(nodes[a])
        return seen

    def path(start, end, cut):
        # After the event, before the instruction witnessed by the stroke.
        before = {start: None}
        queue = deque([start])
        while queue:
            a = queue.popleft()
            for b in nodes[a]:
                if cut and b[1] == 0 and a not in without(b):
                    continue
                if b == end:
                    ans = [b, a]
                    while before[ans[-1]] is not None:
                        ans.append(before[ans[-1]])
                    return ans[::-1]
                if b not in before:
                    before[b] = a
                    queue.append(b)
        return None

    @lru_cache(None)
    def compare(start, end):
        if start not in nodes or end not in nodes:
            return ["unmapped", None]
        p = path(start, end, False)
        if p is None:
            return ["disconnected", None]
        simple = path(start, end, True)
        if simple is None:
            return ["requires loop", p]
        return ["reachable", simple]

    return compare


def cause(r, rule):
    e = r["data"].get("Event", {})
    if not e or e["may"] or e["when"]:
        return None
    w = e["what"]
    if rule == "story_after_scope_end":
        return w.get("Leaves", {}).get("what")
    x = w.get("Transfer", {}).get("Give", {})
    if x.get("method") == "Move":
        return x["from"]["value"]


def run(job):
    d, program, issues = job
    p = json.load(gzip.open(d / "pages" / (program + ".json.gz")))["checks"]
    raw = {b["body"]: b for b in p["rustc"]}
    walks = {}
    w = {b["body"]: b for b in p["witnesses"]}
    m = p["marks"]["list"]
    by_name = dict(p["marks"]["elements"])
    results = []
    for row in issues:
        note = row["rule"]
        passage = m[by_name[row["mark"]]]
        body = passage["body"]
        col = passage["on"]
        if body not in walks:
            walks[body] = graph(raw[body])
        loc = w[body]["locations"]
        pairs = []
        # The named row is the exit row in the report, not necessarily
        # the row number on its later line.
        num = re.search(r"\b(?:at |On )L([0-9]+)", row["why"])
        line = int(num[1]) if num else row["line"]
        for identity, index in by_name.items():
            dot = m[index]
            # Hidden source still takes a model row. Both the reader
            # and the SVG use the printed line in the element id.
            if (
                dot["kind"] != "Dot"
                or dot["on"] != col
                or f"@L{line}:dot:" not in identity
            ):
                continue
            for b, group in dot["reason"]["parts"]:
                if b != body:
                    continue
                for x in group["causes"]:
                    subj = cause(x, note)
                    if not subj or subj["place"] not in col["Column"]["places"]:
                        continue
                    start = x["at"]
                    for own, part in passage["reason"]["parts"]:
                        if own != body:
                            continue
                        for y in part["causes"]:
                            end = y["at"]
                            state, path = walks[body](
                                tuple(loc[start]), tuple(loc[end])
                            )
                            pairs.append(
                                dict(
                                    out=x["fact"],
                                    jump=x.get("jump"),
                                    to=y["fact"],
                                    from_mir=loc[start],
                                    to_mir=loc[end],
                                    reach=state,
                                    path=path,
                                )
                            )
        kinds = {q["reach"] for q in pairs}
        answer = next(
            (
                k
                for k in ("unmapped", "reachable", "requires loop", "disconnected")
                if k in kinds
            ),
            "not paired",
        )
        results.append(dict(issue=row, answer=answer, pairs=pairs))
    return results


def main(old, d, target):
    key = lambda q: (q["program"], q["mark"], q["rule"])
    previous = set(map(key, cases(old)))
    groups = defaultdict(list)
    for q in cases(d):
        if key(q) not in previous:
            groups[q["program"]].append(q)
    target.mkdir(exist_ok=True, parents=True)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        records = [
            r
            for batch in pool.map(
                run, [(d, name, items) for name, items in groups.items()], chunksize=6
            )
            for r in batch
        ]
    file = "later-uses.json"
    (target / (file + ".gz")).write_bytes(
        gzip.compress(json.dumps(records, separators=(",", ":")).encode(), mtime=0)
    )
    summary = {}
    for q in records:
        summary.setdefault(q["issue"]["rule"], Counter())[q["answer"]] += 1
    (target / file).write_text(
        json.dumps(
            dict(programs=len(groups), reports=len(records), results=summary), indent=2
        )
        + "\n"
    )
    print(len(records), summary)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
