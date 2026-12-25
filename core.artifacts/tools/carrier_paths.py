"""Independently follow references to a holder on ordinary and checked paths.

Use a finite set of places reached from one lender, preserving components of
tuples and records through assignments. Follow even potential dependencies
at calls. A path without such a dependency refutes 'borrows x' at this
point. A call receiving x establishes an input, never a returned address.
"""
from collections import defaultdict, deque, Counter
import gzip
import json
from pathlib import Path
import sys
import traceback

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mark_pairs import canonical
from shared_lines import coordinates


def path(p):
    return (p["local"],) + tuple(canonical(s) for s in p["projection"])


def prefix(a, b):
    return b[:len(a)] == a


class Replay:
    def __init__(self, t, origin, graph):
        raw = t["vars"][origin["local"]]
        loans = {path(origin)}
        if raw.get("static"):
            loans.update(path(dict(origin, local=i)) for i, v in enumerate(t["vars"])
                         if v.get("static") and raw["item_path"] == v["item_path"])
        self.loans = loans
        self.events = defaultdict(list)
        self.origins = []
        self.edges = {}
        for e in t["events"]:
            self.events[tuple(e["at"])].append(e)
        for b in t["blocks"]:
            if b["cleanup"]:
                continue
            bb, last = b["end"]
            for s in range(last):
                self.edges[bb, s] = [(bb, s + 1)]
            self.edges[bb, last] = [tuple(e) for e in b[graph] if not t["blocks"][e[0]]["cleanup"]]
        self.before = defaultdict(dict)
        self.after = defaultdict(dict)
        pending = deque([((0, 0), frozenset(), (0,))])
        while pending:
            at, fields, route = pending.popleft()
            if fields in self.before[at]:
                continue
            self.before[at][fields] = route
            assert len(self.before[at]) <= 2048, ("state count", at)
            result = self.update(at, fields)
            if result in self.after[at]:
                continue
            self.after[at][result] = route
            for nxt in self.edges[at]:
                new = route if at[0] == nxt[0] else route + (nxt[0],)
                pending.append((nxt, result, new))

    def update(self, at, fields):
        events = self.events[at]
        writes = [e for e in events if e["k"] in ("Assignment", "CallResult")]
        removed = [path(e["place"]) for e in events if e["k"] in ("Move", "ScopeEnd", "Assignment", "CallResult")]
        result = {v for v in fields if not any(prefix(k, v) for k in removed)}
        for store in writes:
            dst = path(store["place"])
            for e in events:
                if e["k"] not in ("Move", "Copy", "Borrow", "Reservation"):
                    continue
                src = path(e["place"])
                if e["k"] in ("Borrow", "Reservation"):
                    if src in self.loans:
                        result.add(dst)
                        if at not in self.origins:
                            self.origins.append(at)
                    if any(prefix(k, src) or prefix(src, k) for k in fields):
                        result.add(dst)
                    continue
                agg = store.get("aggregate")
                field = ()
                if agg:
                    field = (canonical({"field": e["ordinal"]}),)
                for key in fields:
                    if prefix(src, key):
                        new = dst if store["k"] == "CallResult" else dst + field + key[len(src):]
                        assert len(new) < 48, ("recursive value", new)
                        result.add(new)
                    elif prefix(key, src):
                        # Calls may carry a lifetime on the whole value.
                        result.add(dst)
        return frozenset(result)

    def incoming(self, w, pos, holder):
        loc = lambda n: tuple(w["locations"][n])
        if "Before" in pos:
            streams = [self.before[loc(pos["Before"])]]
        else:
            if "Along" in pos:
                connections = [w["edges"][pos["Along"]]]
            else:
                cut, n = pos["Entering"]
                connections = [w["edges"][e] for e in w["cuts"][cut][3] if w["edges"][e][1] == n]
                if not connections:
                    return self.incoming(w, {"Before": n}, holder)
            streams = [self.after[loc(a)] for a, b in connections if loc(b) in self.edges.get(loc(a), ())]
        ways = {}
        for states in streams:
            for fields, route in states.items():
                reaches = any(prefix(holder, p) or prefix(p, holder) for p in fields)
                ways.setdefault(reaches, route)
        return sorted(ways.items())


def test(page, changes):
    orig, new = coordinates(changes, 0), coordinates(changes, 2)
    assert set(orig) == set(new), (len(orig), len(new), list(orig.keys() - new.keys())[:1])
    data = page["checks"]
    tables = {t["body"]: t for t in data["rustc"]}
    witness = {w["body"]: w for w in data["witnesses"]}
    cache = {}
    report, errors = [], []
    for key in orig:
        try:
            (mid, m, claims, hover, c), = orig[key]
            (current, nm, shown, tooltips, v), = new[key]
            if c["data"] == v["data"]:
                continue
            b = m["body"]
            prior = c["data"]["State"]["Here"]["Carrier"]
            held = v["data"]["State"]["Here"]["Held"]
            assert held == {k: val for k, val in prior.items() if k != "borrows"}
            assert all("IsBorrowing" not in r["claim"] for r in shown)
            assert any("Holds" in r["claim"] for r in shown)
            assert all("that borrows" not in (text or "") for _, text, _ in tooltips)
            pos = c["fact"]["Line"][1]
            holder = path(prior["what"]["place"])
            trace = []
            for lender in prior["borrows"]:
                place = lender["what"]["place"]
                record = dict(name=lender["what"]["text"], place=place)
                for graph in ("targets", "checked_targets"):
                    ident = (b, path(place), graph)
                    if ident not in cache:
                        cache[ident] = Replay(tables[b], place, graph)
                    reader = cache[ident]
                    record["origins"] = reader.origins
                    record[graph] = reader.incoming(witness[b], pos, holder)
                trace.append(record)
            assert trace
            status = []
            for graph in ("targets", "checked_targets"):
                pairs = [x for x in trace if len(x[graph]) == 2 and x["origins"]]
                if pairs:
                    status.append("opposite")
                elif any(any(not present for present, _ in r[graph]) for r in trace):
                    status.append("missing")
                else:
                    status.append("inspect")
            report.append(dict(mid=mid, current=current, prior=hover[0][1], now=tooltips[0][1],
                               body=b, function=tables[b]["name"], position=pos, at=witness[b]["locations"][c["at"]],
                               status=status, lenders=trace))
        except Exception:
            errors.append([orig[key][0][0], traceback.format_exc().splitlines()[-4:]])
    return report, errors


def main(root):
    records, errors = {}, []
    for key, changes in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        try:
            page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
            records[key], issues = test(page, changes)
            errors.extend([key, *e] for e in issues)
        except Exception:
            errors.append([key, traceback.format_exc().splitlines()[-4:]])
    totals = Counter("/".join(r["status"]) for group in records.values() for r in group)
    out = dict(programs=len(records), intervals=totals.total(), counts=totals, errors=errors)
    (root / "carrier-paths.json").write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n")
    with gzip.GzipFile(root / "carrier-paths.json.gz", "wb", mtime=0) as stream:
        stream.write(json.dumps(records, ensure_ascii=False, separators=(",", ":")).encode())
    print(root.name, totals, len(errors), "errors", errors[:1])
    return bool(errors or totals.total() != totals["opposite/opposite"])


if __name__ == "__main__":
    sys.exit(max(main(Path(x)) for x in sys.argv[1:]))
