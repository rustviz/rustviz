"""Check changed outcomes against compiler paths to pre-binding blocks.

Read displayed claims and mark positions. Recover the tested pattern
from the exact source string, and success from the normal and imaginary
targets of the candidates in the separate compiler dump. Do not read
the table's arm IDs or cases.
"""

import sys, os, gzip, json, re
from collections import Counter, defaultdict
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "judge"))
from evidence import Body

root = Path(sys.argv[1])
sources = json.load((root / "sources.json").open())


def candidate_blocks(b, test):
    candidates = defaultdict(list)
    for block in b.next_block.values():
        at = block["end"]
        if (
            not b.active(at)
            or len(block["targets"]) != 1
            or len(block["checked_targets"]) <= len(block["targets"])
        ):
            continue
        l, r = b.site(at)["callsite"]
        if l >= r or not b.src[l:r] in test:
            continue
        # The particular source occurrence must enclose the candidate.
        start = b.src.find(test, max(r - len(test), 0), l + len(test))
        if start < 0:
            continue
        candidates[(start, start + len(test))].append(tuple(at))
    return candidates


def reach(b, start, end, avoid=None):
    seen = {avoid}
    todo = [start]
    while todo:
        u = todo.pop()
        if u == end:
            return True
        if u in seen:
            continue
        seen.add(u)
        todo.extend(b.after(u))
    return False


def proves(b, at, src, dst, test):
    # The destination is given only for a claim about an edge.
    for (lo, hi), candidates in candidate_blocks(b, test).items():

        def in_pattern(q):
            i, j = b.site(q)["callsite"]
            return lo <= i <= j <= hi

        for pred in b.next_block.values():
            decision = tuple(pred["end"])
            if not b.active(decision) or not pred.get("switch") or not in_pattern(decision):
                continue
            succ = b.after(decision)
            # The next evaluation of this very test is a new decision.
            # A failed match in a loop may succeed on the next pass.
            won = {u for u in succ if any(reach(b, u, c, decision) for c in candidates)}
            lost = set(succ) - won
            if not won or not lost:
                continue
            if src == decision:
                if dst in won:
                    return True
                if dst in lost and not in_pattern(dst):
                    return False
            if at == decision:
                continue
            positive = any(reach(b, c, at, decision) for c in candidates)
            negative = any(reach(b, v, at, decision) for v in lost)
            if positive != negative:
                return positive


def judge(ch, mark, bodies, wits):
    when = ch[2][1] or ""
    m = re.fullmatch(r"When (let\s+.*) is (true|false)", when, re.S)
    if not m:
        return "different phrase"
    test = m[1].encode()
    answers = []
    for body, part in mark["reason"]["parts"]:
        w = wits[body]
        b = bodies[body]

        def point(i):
            return tuple(w["locations"][i])

        for q in part["causes"]:
            if q["data"].get("Event", {}).get("when") != when:
                continue
            at = point(q["at"])
            f = q["fact"]
            src = dst = None
            if "End" in f:
                end = w["releases"][f["End"]]
                src = point(end["from"])
                if end.get("to") is not None:
                    dst = point(end["to"])
            elif q["way"] is not None:
                src, dst = map(point, w["edges"][q["way"]])
            answer = proves(b, at, src, dst, test)
            answers.append(answer)
    expected = m[2] == "true"
    if not answers:
        return "no matching event"
    if any(a == (not expected) for a in answers):
        return "opposite"
    if None in answers:
        return "unproved"
    return "proved " + m[2]


def measure(job):
    k, items = job
    cs = json.load(gzip.open(root / "pages" / (k + ".json.gz")))["checks"]
    src = Path(sources[k]).read_bytes()
    bodies = {z["body"]: Body(z, src) for z in cs["rustc"]}
    wits = {z["body"]: z for z in cs["witnesses"]}
    mk = cs["marks"]
    pos = {key.replace(chr(57344), ""): i for key, i in mk["elements"]}
    count = Counter()
    inspect = []
    for ch in items:
        change, before, after, c = ch
        if not after or not after[1] or (before and before[1] == after[1]):
            continue
        mid = after[0]
        if mid not in pos:
            result = "unknown mark"
        else:
            result = judge(ch, mk["list"][pos[mid]], bodies, wits)
        count[result] += 1
        if not result.startswith("proved "):
            inspect.append([k, result, mid, after[1], c])
    return count, inspect


if __name__ == "__main__":
    cases = json.load(gzip.open(root / "claim-changes.json.gz"))
    count = Counter()
    examples = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for counts, other in pool.map(measure, cases.items(), chunksize=6):
            count.update(counts)
            examples.extend(other)
    print(root.name, "pattern checks", dict(count))
    (root / "pattern-grades.json").write_text(
        json.dumps(dict(counts=count, examples=examples), indent=2, ensure_ascii=False) + "\n"
    )
