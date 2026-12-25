"""Check every changed stroke by interval and by raw MIR operand flow.

Run on a --checks directory after mark_pairs.py. No checker slot number
or loan ID is used to infer a lender. For each changed interval, find
an actual untracked shared Ref, follow its operands to a live holder
and compare presence on the incoming ways. Calls here prove dependence
on an operand, never the address a function returns.
"""
import gzip
import html
import json
import os
import re
import subprocess
import sys
import traceback
from collections import Counter, defaultdict, deque
from copy import deepcopy
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mark_pairs import canonical, kind


def coordinates(diffs, side):
    groups = defaultdict(list)
    for record in diffs:
        mid, entry = record[side:side + 2]
        if not entry:
            continue
        m, claims, captions = entry
        assert kind(m) in ("Line", "Bracket"), (mid, kind(m))
        for body, part in m["reason"]["parts"]:
            for cause in part["causes"]:
                fixed = {k: v for k, v in cause.items() if k not in ("data", "forks")}
                place = canonical([body, kind(m), m["on"], m["to"], m["events"], m["falls"], fixed])
                groups[place].append((mid, m, claims, captions, cause))
    return groups


def edges(t):
    successors = {}
    for b in t["blocks"]:
        if b["cleanup"] or not b["real"]:
            continue
        block, end = b["end"]
        for i in range(end):
            successors[block, i] = [(block, i + 1)]
        successors[block, end] = [tuple(p) for p in b["targets"]
                                  if t["blocks"][p[0]]["real"] and not t["blocks"][p[0]]["cleanup"]]
    return successors


def meet(values):
    values = list(values)
    assert values
    certain, possible = zip(*values)
    return set.intersection(*certain), set.union(*possible)


def compiler_uses(root, program, t):
    """Ask rustc directly about liveness-only uses such as PlaceMention.

    These deliberately aren't read events. Match the body and check the
    complete MIR point set before accepting a use of a binding.
    """
    tc = Path(os.environ["TC"])
    folder = (root / "nll" / program).resolve()
    folder.mkdir(exist_ok=True, parents=True)
    src = json.loads((root / "sources.json").read_bytes())[program]
    subprocess.run([str(tc / "bin/rustc"), "--sysroot", str(tc), "--edition=2024",
                    "--emit=metadata", "--crate-name=user_code", "--crate-type=lib",
                    "--out-dir", str(folder), "-Znll-facts", "-Znll-facts-dir=" + str(folder),
                    src], check=True, capture_output=True, timeout=60, cwd=folder)
    facts = folder / t["name"].replace("::", "-")
    cfg = (facts / "cfg_edge.facts").read_text()
    slots = {(int(b), int(i)) for b, i in re.findall(r'Start\(bb(\d+)\[(\d+)\]\)', cfg)}
    assert slots == {(b, i) for block in t["blocks"] for b, last in [block["end"]]
                     for i in range(last + 1)}
    uses = (facts / "var_used_at.facts").read_text().splitlines()
    return {tuple(map(int, re.fullmatch(r'"_(\d+)"\t"Mid\(bb(\d+)\[(\d+)\]\)"', row).groups()))
            for row in uses}


class Flow:
    def __init__(self, t, aliases, root, program):
        self.t = t
        self.aliases = aliases
        self.root, self.program = root, program
        self.used_at = None
        self.origins = []
        self.edges = edges(t)
        self.ev = defaultdict(list)
        for e in t["events"]:
            self.ev[tuple(e["at"])].append(e)
            if (e["k"] == "Borrow" and e["kind"] == "Shared" and e["loan"] is None
                    and e["place"] in aliases and tuple(e["at"]) in self.edges):
                self.origins.append(e)
        assert self.origins, aliases
        self.start = {tuple(e["at"]) for e in self.origins}
        self.before, self.after = {(0, 0): (set(), set())}, {}
        work = deque(self.before)
        while work:
            at = work.popleft()
            new = self.transfer(at, self.before[at], aliases)
            if self.after.get(at) == new:
                continue
            self.after[at] = new
            for nxt in self.edges[at]:
                value = new if nxt not in self.before else meet((self.before[nxt], new))
                if self.before.get(nxt) != value:
                    self.before[nxt] = value
                    work.append(nxt)

    def transfer(self, at, incoming, aliases):
        events = self.ev[at]
        stores = [e["place"] for e in events if e["k"] in ("Assignment", "CallResult")]
        # Two-phase &mut self arguments to Iterator::next first
        # issue a Reservation, which is itself a reference operand.
        inputs = {e["place"]["local"] for e in events
                  if e["k"] in ("Move", "Copy", "Borrow", "Reservation")}
        lost = {e["place"]["local"] for e in events if e["k"] in ("Move", "ScopeEnd")
                and not e["place"]["projection"]}
        reset = any(p["local"] == a["local"] and not p["projection"] and
                    not self.t["vars"][a["local"]].get("static") for p in stores for a in aliases)

        def step(state):
            result = set() if reset else state - lost
            for place in stores:
                if not place["projection"]:
                    result.discard(place["local"])
                if at in self.start or inputs & state:
                    result.add(place["local"])
            return result

        return tuple(map(step, incoming))

    def incoming(self, witness, cause):
        _, pos = cause["fact"]["Line"]
        loc = lambda n: tuple(witness["locations"][n])
        if "Before" in pos:
            assert cause["at"] == pos["Before"]
            at = loc(pos["Before"])
            return at, self.before[at]
        if "Along" in pos:
            a, b = witness["edges"][pos["Along"]]
            assert loc(b) in self.edges[loc(a)]
            return loc(b), self.after[loc(a)]
        cut, n = pos["Entering"]
        assert n in witness["cuts"][cut][2]
        prev = [a for e in witness["cuts"][cut][3] for a, b in [witness["edges"][e]] if b == n]
        assert all(loc(n) in self.edges[loc(a)] for a in prev)
        return loc(n), meet(self.after[loc(a)] for a in prev) if prev else self.before[loc(n)]

    def next_use(self, at, holder):
        seen, work = set(), deque([at])
        while work:
            point = work.popleft()
            if point in seen:
                continue
            seen.add(point)
            events = [e for e in self.ev[point] if e.get("place", {}).get("local") == holder]
            for e in events:
                if e["k"] in ("Borrow", "Reservation", "Move", "Copy", "Read", "Inspect", "DropSite", "Discriminant"):
                    return [point, e["k"]]
            if not any(e["k"] in ("Assignment", "CallResult", "ScopeEnd")
                       and not e["place"]["projection"] for e in events):
                work.extend(self.edges[point])
        if self.used_at is None:
            self.used_at = compiler_uses(self.root, self.program, self.t)
        return next(([p, "var_used_at"] for p in sorted(seen) if (holder, *p) in self.used_at), None)

    def paths(self, witness, cause, holder, dst):
        """Get one actual, unmerged path per claimed outcome.

        Remember the first matching fork exit. Keep another candidate
        with the exit still unset in case it is taken on a later pass.
        """
        _, pos = cause["fact"]["Line"]
        arrivals = None
        if "Along" in pos:
            arrivals = [pos["Along"]]
        elif "Entering" in pos:
            cut, n = pos["Entering"]
            arrivals = [e for e in witness["cuts"][cut][3] if witness["edges"][e][1] == n] or None
        if arrivals:
            arrivals = {tuple(witness["locations"][witness["edges"][e][0]]) for e in arrivals}
        fork, = cause["forks"]
        work = deque([((0, 0), frozenset(), None, (0,))])
        seen, found = set(), {}
        while work and len(found) < 2:
            at, state, choice, path = work.popleft()
            if (at, state, choice) in seen:
                continue
            seen.add((at, state, choice))
            updated, _ = self.transfer(at, (set(state), set(state)), self.aliases)
            for nxt in self.edges[at]:
                options = [choice]
                a, b = (nxt[0], at[0]) if fork["entering"] else (at[0], nxt[0])
                if nxt[1] == 0 and choice is None and a == fork["at"] and b in fork["along"]:
                    options.append(fork["along"].index(b))
                trace = path + (nxt[0],) if nxt[1] == 0 else path
                for via in options:
                    if nxt == dst and (not arrivals or at in arrivals):
                        if via is not None and (holder in updated) == (via == 0):
                            found.setdefault(via, trace)
                    work.append((nxt, frozenset(updated), via, trace))
        assert set(found) == {0, 1}, ("opposite ways", dst, holder, fork, found)
        return [found[0], found[1]]


def check(doc, item, earlier, flows, root, program):
    mid, mark, claims, captions, c = item
    body = mark["body"]
    t, = [r for r in doc["rustc"] if r["body"] == body]
    w, = [r for r in doc["witnesses"] if r["body"] == body]
    col = mark["on"]["Column"]
    owner = col["places"][0]
    loan = c["data"]["State"]["Here"]["Lent"]
    what = loan["loan"]["what"]
    assert what["place"] == owner
    assert loan["line"] is None and loan["loan"]["how"] == "Shared" and "id" not in loan["loan"]
    assert loan["by"] and loan["may"] == bool(c.get("forks"))
    for fork in c.get("forks", []):
        x, y = fork["along"]
        assert x != y and not fork["failure_only"]
        if not fork["entering"]:
            assert {x, y} <= {a for a, _ in t["blocks"][fork["at"]]["checked_targets"]}
    target = dict(what=what, by=loan["by"], may=loan["may"], how="Shared", line=None)
    assert any(q["claim"].get("Borrowed") == target for q in claims)
    _, text, _ = captions[0]
    text = html.unescape(text)
    assert ("may be borrowed immutably by" if loan["may"] else "is borrowed immutably by") in text
    assert what["text"] in text and all(h["text"] in text for h in loan["by"])
    key = (body, col["hash"])
    if key not in flows:
        flows[key] = Flow(t, col["places"], root, program)
    flow = flows[key]
    at, (always, ever) = flow.incoming(w, c)
    holders = []
    reported = list(loan["by"])
    previous = earlier["data"]["State"]["Here"]
    if "Lent" in previous:
        prior = previous["Lent"]
        assert {**loan, "by": prior["by"]} == prior
        for holder in prior["by"]:
            reported.remove(holder)
    else:
        assert previous["Held"]["what"] == what
    assert reported
    for h in reported:
        local = h["place"]["local"]
        assert not h["place"]["projection"] and local != owner["local"]
        assert any(n["name"] == h["var"] for n in t["vars"][local].get("names", []))
        use = flow.next_use(at, local)
        assert use, ("no later use", h, at)
        assert local in ever and (local in always) != loan["may"], ("coverage", h, at, always, ever, loan["may"])
        paths = flow.paths(w, c, local, at) if loan["may"] else None
        holders.append([h["text"], local, use, paths])
    return [mid, body, c["interval"], at, list(earlier["data"]["State"]["Here"]),
            owner, what["text"], holders, loan["may"], sorted(flow.start)]


def route(doc, record):
    """Check fork routing separately from claims about available storage."""
    mid, mark, claims, captions, cause = record
    state = cause["data"]["State"]
    start, end = cause["interval"]
    assert start < end
    assert state == "Elsewhere" or state == {"Inside": {"above": start, "below": end}}, (mid, state)
    assert mark["state"]["waits"] == (state == "Elsewhere")
    body = mark["body"]
    w, = [w for w in doc["witnesses"] if w["body"] == body]
    _, pos = cause["fact"]["Line"]
    if "Along" in pos:
        edge = pos["Along"]
        assert w["edges"][edge][1] == cause["at"]
        assert set(cause["arms"]) <= set(w["edge_arms"][edge])
    if state == "Elsewhere":
        assert "Along" in pos and "another path" in captions[0][1]
        # The empty alternative of an if-let has no written arm. Require
        # a real fork on its way. Follow the edge itself, including the
        # end of the empty way after a nested join.
        if not cause["arms"]:
            graph = next(t for t in doc["rustc"] if t["body"] == body)
            cfg = edges(graph)
            pred = defaultdict(list)
            for src, exits in cfg.items():
                for dst in exits:
                    pred[dst].append(src)
            a, b = w["edges"][pos["Along"]]
            at, to = map(tuple, (w["locations"][a], w["locations"][b]))
            assert to in cfg[at]
            seen, pending, forks = set(), [at], []
            while pending:
                point = pending.pop()
                if point in seen:
                    continue
                seen.add(point)
                if len(cfg[point]) >= 2:
                    forks.append(point)
                else:
                    pending.extend(pred[point])
            assert forks
            pos = {**pos, "forks": sorted(forks)}
    else:
        assert not claims
    return [mid, body, cause["interval"], state, cause["arms"], pos]


def challenge(doc, item, prior, root, program, damage):
    """Vary the evidence while all three descriptions still agree."""
    mid, mark, claims, captions, cause = item
    body = mark["body"]
    t, = [r for r in doc["rustc"] if r["body"] == body]
    aliases = mark["on"]["Column"]["places"]

    def reject(why, changed=item, events=None):
        raw = doc if events is None else {**doc, "rustc": [dict(t, events=events)]}
        try:
            check(raw, changed, prior, {}, root, program)
        except AssertionError:
            damage[why] += 1
        else:
            raise RuntimeError((program, mid, why))

    reject("no shared origin", events=[
        e for e in t["events"] if not (e["k"] == "Borrow" and e["place"] in aliases)
    ])
    if not cause.get("forks"):
        return
    invalid = deepcopy(item)
    fork, = invalid[-1]["forks"]
    fork["along"][1] = fork["along"][0]
    reject("same way twice", invalid)

    # Switch to certainty in the reason, claim and caption together.
    invalid = deepcopy(item)
    invalid[-1].pop("forks")
    invalid[-1]["data"]["State"]["Here"]["Lent"]["may"] = False
    for record in invalid[2]:
        if "Borrowed" in record["claim"]:
            record["claim"]["Borrowed"]["may"] = False
    invalid[3][0][1] = invalid[3][0][1].replace("may be borrowed", "is borrowed")
    reject("unconditional on opposite ways", invalid)


def verify(root):
    stats, results, errors, routing, damage = Counter(), {}, [], {}, Counter()
    for key, diffs in map(json.loads, gzip.open(root / "mark-pairs.jsonl.gz")):
        try:
            doc = json.load(gzip.open(root / "pages" / (key + ".json.gz")))["checks"]
            old, new = (coordinates(diffs, side) for side in (0, 2))
            if old.keys() != new.keys():
                changes = {}
                for name, side, other in [("before", old, new), ("after", new, old)]:
                    changes[name] = [route(doc, x) for point in sorted(side.keys() - other.keys())
                                     for x in side[point]]
                routing[key] = changes
                for point in old.keys() - new.keys():
                    old.pop(point)
                for point in new.keys() - old.keys():
                    new.pop(point)
        except (ValueError, KeyError, TypeError, IndexError, AssertionError) as e:
            errors.append([key, traceback.extract_tb(e.__traceback__)[-1].lineno, str(e)])
            continue
        records, flows = [], {}
        for anchor, group in old.items():
            after = list(new[anchor])
            for prior in group:
                try:
                    a = prior[-1]
                    match = next((item for item in after if item[-1] == a), None)
                    if match and prior[1]["kind"] != match[1]["kind"]:
                        # A split can put the same entrance on a parallel stroke.
                        assert a["arms"] and kind(prior[1]) == kind(match[1]) == "Line"
                        assert prior[1]["kind"]["Line"]["beside"] != match[1]["kind"]["Line"]["beside"]
                        assert prior[2] == match[2]
                        assert {prior[3][0][0], match[3][0][0]} == {"line", "branch_line"}
                        assert [r[1:] for r in prior[3]] == [r[1:] for r in match[3]]
                        stats["same state, different lane"] += 1
                    if match:
                        after.remove(match)
                        assert prior[1]["state"] == match[1]["state"]
                        stats["same interval"] += 1
                        continue
                    assert len(after) == 1
                    current = after.pop()
                    record = check(doc, current, a, flows, root, key)
                    challenge(doc, current, a, root, key, damage)
                    records.append(record)
                    stats["possible" if record[8] else "certain"] += 1
                except (ValueError, TypeError, KeyError, IndexError, AssertionError) as e:
                    errors.append([key, prior[0], a.get("interval"), traceback.extract_tb(e.__traceback__)[-1].lineno, str(e)])
            if after:
                errors.append([key, "surplus", len(after)])
        results[key] = records
    stats["programs"] = len(results)
    (root / "shared-lines.json").write_text(json.dumps(dict(counts=stats, damage=damage, errors=errors, routes=routing), indent=1, ensure_ascii=False) + "\n")
    with gzip.GzipFile(root / "shared-records.json.gz", "wb", mtime=0) as out:
        out.write(canonical(results).encode())
    print(root.name, stats, "errors", len(errors), flush=True)
    assert not errors


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
