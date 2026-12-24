"""Which gap comes first on this *outgoing edge*? Walk the exported
CFG forward from each release and stop exactly at incoming ways of
source gaps. Compare the selected restriction, the serialized claim,
and the final XML text, including the converse when there is no limit.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip
import json
import os
import sys
from xml.etree import ElementTree


def key(x):
    return json.dumps(x, sort_keys=True, separators=(",", ":"))


class Gaps:
    def __init__(self, w, rustc):
        self.w = w
        t = w["gap_table"]
        self.issued = {l["loan"]: l["at"] for l in rustc["loans"]}
        self.states = {(s, key(at)): label for s, at, label, group in t["states"]}
        self.loans = {(s, key(at)): group for s, at, label, group in t["states"]}
        self.slots = t["slots"]
        incoming = defaultdict(set)
        self.next = defaultdict(list)
        self.pred = incoming
        self.cuts = defaultdict(set)
        for e, (left, right) in enumerate(w["edges"]):
            incoming[right].add(e)
            self.next[left].append(e)
        for i, (_, _, nodes, ways, analysis) in enumerate(w["cuts"]):
            for n in nodes:
                subset = incoming[n].intersection(ways)
                at = {"Before": n}
                if subset and subset != incoming[n]:
                    if not analysis and len(subset) == 1:
                        at = {"Along": next(iter(subset))}
                    else:
                        at = {"Entering": [i, n]}
                for e in subset:
                    self.cuts[e].add(key(at))

    def first(self, e):
        stops = set()
        todo = [e] if e is not None else []
        seen = set()
        while todo:
            here = todo.pop()
            if here in seen:
                continue
            seen.add(here)
            if here in self.cuts:
                stops.update(self.cuts[here])
            else:
                todo.extend(self.next[self.w["edges"][here][1]])
        return sorted(stops)

    def continues(self, origin, at, loan):
        # Independent converse walk. Start on the incoming ways to
        # this precise gap. Never pick up a loan newly issued at a
        # later point, nor one from another predecessor of a join.
        todo = [e for e, stops in self.cuts.items() if at in stops]
        visited = set()
        while todo:
            e = todo.pop()
            if e in visited or loan not in self.w["active"][e]:
                continue
            if e == origin:
                return True
            visited.add(e)
            left = self.w["edges"][e][0]
            if self.w["locations"][left] != self.issued[loan]:
                todo.extend(p for p in self.pred[left] if p not in self.cuts)
        return False

    def expected(self, i):
        r = self.w["releases"][i]
        s, place = self.slots[i]
        stops = self.first(r["edge"])
        if not stops:
            return "no gap", [], None
        if s is None:
            return "no column", stops, None
        if any((s, at) not in self.states for at in stops):
            return "error unaccounted gap", stops, None
        labels = [self.states[s, at] for at in stops]
        if len(set(map(key, labels))) != 1:
            return "ways differ", stops, None
        if not labels[0]:
            return "no lending", stops, None
        words, (said,) = labels[0]
        c = said["claim"]["Borrowed"]
        if place is None or place != c["what"].get("place"):
            return "different place", stops, None
        loans = {l for at in stops for l in self.loans[s, at]}
        if c["loan"] not in loans:
            return "error missing active loan", stops, None
        if r["loan"] in loans:
            return "same loan on other way", stops, None
        if any(not self.continues(r["edge"], at, loan) for loan in loans for at in stops):
            return "no common way", stops, None
        return "limit", stops, (words, said)


def verify(stops, label, after):
    if label is None:
        return not after
    if not after or sorted(map(key, after["gaps"])) != stops:
        return False
    loan = dict(after["limit"])
    loan.update(loan.pop("loan"))
    return label[1] == {"claim": {"Borrowed": loan}}


def agrees(texts, words, claims, expected, old):
    if expected != claims or not texts:
        return False
    # Each gap must be present literally, in the same order as
    # the newly inserted state claims. Check the surrounding tooltip
    # against the frozen page as well.
    for text in texts:
        rest = text
        before = ""
        for w in words:
            start, sep, rest = rest.partition(" " + w)
            if not sep:
                return False
            before += start
        if before + rest not in old:
            return False
    return True


def captions(p):
    texts = defaultdict(set)
    for node in ElementTree.fromstring(p["timeline_panel"]).iter():
        mid = node.get("data-rv-id")
        if mid:
            texts[mid].add(node.get("data-tooltip-text", ""))
    return texts


def one(task):
    root, prior, f = task
    p = json.load(gzip.open(root / "pages" / (f + ".json.gz")))
    checks = p["checks"]
    raw = {b["body"]: b for b in checks["rustc"]}
    w = {b["body"]: Gaps(b, raw[b["body"]]) for b in checks["witnesses"]}
    marks = checks["marks"]
    texts = captions(p)
    old = None
    result = []
    count = Counter()
    bad = []

    for mid, idx in marks["elements"]:
        m = marks["list"][idx]
        by_case = defaultdict(list)
        ends = []
        for body, part in m["reason"]["parts"]:
            got = part.get("following", {})
            ids = {a["fact"]["End"] for a in part["causes"] if "End" in a["fact"]}
            if set(map(int, got)) - ids:
                bad.append(("no such end", mid, body))
            for cause in part["causes"]:
                if "End" not in cause["fact"]:
                    continue
                i=cause["fact"]["End"]
                way=cause["data"]["Event"].get("when")
                kind, stops, label = w[body].expected(i)
                after = got.get(str(i))
                record = [mid, body, i, kind, stops, label]
                result.append(record)
                ends.append(i)
                count[kind] += 1
                if kind.startswith("error") or not verify(stops, label, after):
                    bad.append(("wrong restriction", record, after))
                if label is not None:
                    if verify(stops, label, None):
                        bad.append(("missed deletion", mid))
                    count["deletion rejected"] += 1
                    if label not in by_case[way]:
                        by_case[way].append(label)
                else:
                    if verify(stops, None, {"gaps": stops}):
                        bad.append(("missed addition", mid))
                    count["addition rejected"] += 1
        if not ends:
            continue
        count["end marks"] += 1
        claims = p["claims"][mid]
        if not by_case:
            if any("Borrowed" in x["claim"] for x in claims):
                bad.append(("unjustified addition",mid))
            continue
        if old is None:
            old = json.load(gzip.open(prior / "pages" / (f + ".json.gz")))
            before_text = captions(old)
        before = old["claims"][mid]
        expected = []
        words = []
        for n, x in enumerate(before):
            expected.append(x)
            if n+1 == len(before) or before[n+1].get("when") != x.get("when"):
                for literal, state in by_case.get(x.get("when"), []):
                    expected.append(state)
                    words.append(literal)
        if not agrees(texts[mid], words, claims, expected, before_text[mid]):
            bad.append(("wording", mid, sorted(texts[mid]), words, claims, expected))
        count["marks with restriction"] += 1
        count[m["kind"] if type(m["kind"]) is str else "line"] += 1
        if len(by_case)>1:
            count["multiple conditions"] += 1
        if agrees(texts[mid], words[:-1] + [words[-1] + "X"], claims, expected, before_text[mid]):
            bad.append(("missed changed words", mid))
        count["wrong text rejected"] += 1
        if len(set(words)) > 1:
            if agrees(texts[mid], words[::-1], claims, expected, before_text[mid]):
                bad.append(("missed exchange", mid))
            count["exchanged orders rejected"] += 1
    return f, result, bad, count


if __name__ == "__main__":
    root = Path(sys.argv[1])
    prior = Path(sys.argv[2])
    paths = json.load(open(root / "sources.json"))
    total = Counter()
    programs = Counter()
    records = {}
    problems = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for tag, result, errors, counts in pool.map(one, ((root,prior,f) for f in sorted(paths)), chunksize=8):
            total.update(counts)
            programs.update(counts.keys())
            if result:
                records[tag] = result
            if errors:
                problems[tag] = errors
    counts = {k: [total[k], programs[k]] for k in sorted(total)}
    (root / "next-wording.json.gz").write_bytes(gzip.compress(
        json.dumps(dict(counts=counts, problems=problems, records=records),
                   ensure_ascii=False, separators=(",", ":")).encode(), mtime=0))
    print(root.name, "end and next gap, cases/programs", counts,
          "failures", sum(map(len, problems.values())), "in", len(problems))
    if problems:
        print(str(next(iter(problems.items())))[:360])
    assert not problems
