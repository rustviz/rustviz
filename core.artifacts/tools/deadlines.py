"""Audit every numeric restriction on the page.

Walk forward from each cited gap to each first edge without the
restriction, including paths around a loop. Check the independent
rustc LoanEnd and the byte range to which rustc attributes the edge.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import json, gzip, os, sys, re, html
from xml.etree import ElementTree


class Events:
    def __init__(self, v, w, src):
        self.v = v
        self.w = w
        self.src = src
        self.origin = defaultdict(set)
        self.cases = {}
        self.out = defaultdict(list)
        for i, (x, y) in enumerate(w["edges"]):
            self.out[x].append((i, y))
        self.ends = defaultdict(set)
        for e in v["events"]:
            if e["k"] == "LoanEnd" and not e["imaginary"]:
                self.ends[tuple(e["at"]), tuple(e["successor"])].add(e["loan"])
        self.stop = defaultdict(set)
        self.on = defaultdict(set)
        for l in v["loans"]:
            if not l["kind"].startswith(("Shared", "Mut")):
                continue
            n = l["loan"]
            self.cases[n] = l
            self.origin[json.dumps(l["place"]), l["kind"] == "Shared"].add(n)

    def mark(self, release, row):
        r = self.w["releases"][release]
        if r["edge"] is not None:
            self.stop[r["edge"], r["loan"]].add(row)

    def site(self, n):
        a, b = self.w["locations"][n]
        return self.v["sites"][f"bb{a}[{b}]"]

    def reaching(self, point, loan):
        ((key, n),) = point.items()
        w = self.w
        if key == "Along":
            n = w["edges"][n][1]
        elif key == "Entering":
            n = n[1]
        else:
            assert key == "Before", point
        ids = self.origin[json.dumps(loan["what"]["place"]), loan["how"] == "Shared"]
        loc = w["locations"]
        queue = [n]
        seen = set()
        proof = []
        while queue:
            x = queue.pop()
            if x in seen:
                continue
            seen.add(x)
            if not self.out[x]:
                proof.append((x, None, [], [], self.site(x)))
            for e, y in self.out[x]:
                if ids.intersection(w["active"][e]):
                    queue.append(y)
                    continue
                raw = ids.intersection(self.ends[tuple(loc[x]), tuple(loc[y])])
                marks = set(r for i in raw for r in self.stop[e, i])
                proof.append((x, e, sorted(raw), sorted(marks), self.site(x)))
        return proof, len(seen)


def check(q, src):
    d = q["checks"]
    marks = d["marks"]
    text = {
        node.get("data-rv-id"): html.unescape(node.get("data-tooltip-text", ""))
        for node in ElementTree.fromstring(q["timeline_panel"]).iter()
    }
    file_rows = {v: int(k) for k, v in (d.get("rows") or {}).items()}
    positions = {n for n in file_rows}
    if file_rows:
        assert len(file_rows) == len(d["rows"]) and positions == set(
            range(1, len(positions) + 1)
        )
    raw = {v["body"]: v for v in d["rustc"]}
    w = {x["body"]: x for x in d["witnesses"]}
    bodies = {}

    def walk(b):
        if b not in bodies:
            bodies[b] = Events(raw[b], w[b], src)
        return bodies[b]

    stats = Counter()
    queries = []
    for mid, i in marks["elements"]:
        m = marks["list"][i]
        row = (m["rows"] or [0])[0]
        for b, part in m["reason"]["parts"]:
            for reason in part["causes"]:
                f = reason["fact"]
                if not isinstance(f, dict):
                    continue
                if "End" in f:
                    events = walk(b)
                    release = f["End"]
                    loan = events.w["releases"][release]["loan"]
                    visible = any(
                        "BorrowEnds" in x["claim"]
                        and loan in x["claim"]["BorrowEnds"]["loans"]
                        for x in q["claims"].get(mid, [])
                    )
                    if visible and re.search(
                        r"borrow of .+? (?:ends|may end) here", text.get(mid, ""), re.I
                    ):
                        events.mark(release, row)
                    elif visible:
                        stats["end mark without words"] += 1
                    else:
                        stats["end without explicit loan"] += 1
                if "Line" in f:
                    st = reason["data"].get("State", {})
                    lent = st.get("Here", {}) if isinstance(st, dict) else {}
                    if isinstance(lent, dict) and "Lent" in lent:
                        queries.append(
                            [mid, b, row, lent["Lent"], [f["Line"][1]], "line"]
                        )
            for a in part.get("following", {}).values():
                queries.append([mid, b, row, a["limit"], a["gaps"], "after"])
    details = []
    for mid, b, row, r, pts, kind in queries:
        cls = [
            c["claim"]["Borrowed"] for c in q["claims"][mid] if "Borrowed" in c["claim"]
        ]
        line = r.get("line")
        l = r["loan"]
        if not any(
            x.get("line") == line
            and x.get("loan") == l.get("loan")
            and x["what"] == l["what"]
            for x in cls
        ):
            stats["unmatched"] += 1
        if not line:
            stats["no line " + kind] += 1
            continue
        stats["numeric " + kind] += 1
        printed = line
        line = file_rows[printed] if file_rows else printed
        if line != printed:
            stats["renumbered"] += 1
        ev = walk(b)
        proof = []
        seen = 0
        for p in pts:
            ends, count = ev.reaching(p, l)
            proof.extend(ends)
            seen += count
        problems = set()
        if not re.search(r"\bUntil L" + str(printed) + r"\b", text.get(mid, "")):
            problems.add("hover lacks deadline")
        if not proof:
            problems.add("infinite")
        if line <= row:
            problems.add("backwards " + kind)
        for x, e, ends, marks, s in proof:
            a, z = s["callsite"]
            high = src.count(b"\n", 0, z) + 1
            if not ends:
                problems.add("no raw end")
            if not marks:
                problems.add("no matching mark")
            elif marks != [line]:
                problems.add("different mark")
            if not s["line"] <= line <= high:
                problems.add("outside")
            if s["line"] != line:
                problems.add("not start")
            if "Desugaring(ForLoop)" in s["lowering"] and high != line:
                problems.add("for")

        def matches(here, l, paths):
            return (
                l > here
                and paths
                and all(ends and marks == [l] for x, e, ends, marks, site in paths)
            )

        if matches(row, line, proof):
            assert not matches(line, line, proof)
            assert not matches(row, line + 1, proof)
            assert not matches(
                row, line, [(x, e, ends, [], s) for x, e, ends, ms, s in proof]
            )
            stats["matching end on every way"] += 1
        else:
            stats["wrong or missing end"] += 1
        stats.update(problems)
        if len(proof) > 1:
            stats["many ways"] += 1
        details.append([mid, b, row, l, pts, line, proof, seen, sorted(problems)])
    return stats, details


def one(k):
    q = json.load(gzip.open(root / "pages" / (k + ".json.gz")))
    return k, *check(q, Path(paths[k]).read_bytes())


root = Path(sys.argv[1])
paths = json.load(open(root / "sources.json"))
if __name__ == "__main__":
    total = Counter()
    files = Counter()
    evidence = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, c, rows in pool.map(one, sorted(paths), chunksize=9):
            total.update(c)
            files.update(c.keys())
            if rows:
                evidence[k] = rows
    summary = {z: [n, files[z]] for z, n in total.items()}
    print(root.name, "deadlines", summary)
    (root / "deadlines.json").write_text(json.dumps(summary, indent=2) + "\n")
    (root / "deadlines.json.gz").write_bytes(
        gzip.compress(json.dumps(evidence, ensure_ascii=False).encode(), mtime=0)
    )
