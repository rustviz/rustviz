"""What if one borrow-end sentence points at several instructions?
For the residual groups in end_inputs.py, follow ordinary edges,
issuing and expiring only the loans in question from rustc. A subject
is counted once per pass if a release site for a live loan naming that
subject is taken. Cut the set of releases (but not the loans) on a
back edge so that two iterations cannot justify an "and".
"""

from pathlib import Path
import sys, json, gzip
from collections import Counter, defaultdict, deque

sys.path.insert(0, str(Path(__file__).resolve().parent))
from end_inputs import Regions, identity


def back_edges(targets):
    finished = set()
    stack = set()
    edges = set()

    def visit(u):
        if u in finished:
            return
        stack.add(u)
        for v in targets[u]:
            if v in stack:
                edges.add((u, v))
            else:
                visit(v)
        stack.remove(u)
        finished.add(u)

    visit(0)
    return edges


def samples(page, row):
    checks = page["checks"]
    mid = row["mid"]
    claim = row["claim"]
    index = row["index"]
    i = dict(checks["marks"]["elements"])[mid]
    m = checks["marks"]["list"][i]
    body = m["body"]
    w = next(q for q in checks["witnesses"] if q["body"] == body)
    b = next(q for q in checks["rustc"] if q["body"] == body)
    graph = Regions(b)
    back = back_edges(graph.targets)
    loans = frozenset(claim["loans"])
    labels = set(map(identity, claim["of"]))
    releases = defaultdict(set)
    locations = w["locations"]
    for part, l in checks["steps"][str(i)][index]:
        bid, h = m["reason"]["parts"][part]
        z = h["causes"][l]
        fact = z["fact"]
        if "End" not in fact:
            continue
        r = w["releases"][fact["End"]]
        if r["loan"] not in loans:
            continue
        assert bid == body
        what = z["data"]["Event"]["what"]
        loan = (
            what["End"]["loan"]
            if "End" in what
            else what["Transfer"]["Back"]["to"]["value"]
        )
        n, s = locations[r["from"]]
        edge = (
            locations[r["to"]][0]
            if r["to"] is not None and b["blocks"][n]["end"] == [n, s]
            else None
        )
        for name in [loan["what"], *loan.get("also", [])]:
            releases[n, s].add((edge, r["loan"], identity(name)))
    assert labels == {a for v in releases.values() for _, _, a in v}
    todo = deque([(0, frozenset(), frozenset(), ())])
    seen = set()
    results = {}
    while todo:
        n, active, done, path = todo.popleft()
        if (n, active, done) in seen:
            continue
        seen.add((n, active, done))
        assert len(seen) < 200000
        actual = set(active)
        took = set(done)
        edges = defaultdict(set)
        changes = dict(graph.steps.get(n, ()))
        for s in range(b["blocks"][n]["end"][1] + 1):
            if s in changes:
                kill, add = changes[s]
                actual -= kill
                actual |= add & loans
            for edge, loan, name in releases.get((n, s), ()):
                if loan not in actual:
                    continue
                if edge is None:
                    took.add(name)
                else:
                    edges[edge].add(name)
        for v in graph.targets[n] or [None]:
            after = frozenset(took | edges[v])
            if v is None or (n, v) in back:
                if after:
                    results.setdefault(after, path + (n,))
                after = frozenset()
                rest = ()
            else:
                rest = path + (n,)
            if v is not None:
                todo.append((v, frozenset(actual), after, rest))
    return [
        dict(
            missing=[json.loads(k) for k in sorted(labels - all_seen)], path=list(path)
        )
        for all_seen, path in results.items()
    ]


def audit(d):
    findings = json.load(open(d / "end-inputs.json"))
    stats = Counter()
    cases = {}
    for key, rows in findings["cases"].items():
        selected = [
            r
            for r in rows
            if r["family"] == "several" and r["normal"] == "several points"
        ]
        if not selected:
            continue
        page = json.load(gzip.open(d / "pages" / (key + ".json.gz")))
        for row in selected:
            visits = samples(page, row)
            description = (
                "unmapped"
                if not visits
                else "all" if all(not v["missing"] for v in visits) else "missing"
            )
            stats[description] += 1
            cases.setdefault(key, []).append(dict(row=row, paths=visits))
    (d / "end-passes.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(d, stats, flush=True)


if __name__ == "__main__":
    for d in map(Path, sys.argv[1:]):
        audit(d)
