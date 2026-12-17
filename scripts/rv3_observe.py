"""Exact occurrence and pointer evidence shared by observation rules."""
from collections import defaultdict
from dataclasses import dataclass
import re

import rv3_readback as rb
from rv3_words import clauses, path
from rv3_inventory import inventory, loc, unnamed_value


def only(items):
    it = iter(items)
    x = next(it, None)
    return x if next(it, None) is None else None


def quote(text):
    return re.escape(text)


def statement(text):
    prefix = ""
    while (m := path.match(text)):
        prefix += m[0]
        text = text[m.end():]
    return prefix, text


@dataclass
class Reading:
    target: int
    m: rb.Mark
    # Each style has its own sentence boundaries. Do not assume the
    # same number of sentences or the same order.
    words: list

    def match(self, explain, brief, *, context=None):
        refs = []
        for seq, pattern in zip(self.words, (explain, brief), strict=True):
            selectors = [pattern] if isinstance(pattern, str) else pattern
            for i in range(len(seq) + 1 - len(selectors)):
                interval = seq[i:i + len(selectors)]
                if all(re.fullmatch(rx, body) for (_, body), rx in zip(interval, selectors, strict=True)):
                    if context and not context(self.m, seq, i, len(interval)):
                        continue
                    refs.append([i, len(interval)])
                    break
            else:
                return None
        return (self.target, *refs)


def pointer_targets(d):
    from rv3_surfaces import bind_temporaries
    from dataclasses import replace
    d.temp_bindings = bind_temporaries(d)
    for i, m in enumerate(d.marks):
        if not m.binding and m.handle in d.temp_bindings:
            m = replace(m, binding=d.temp_bindings[m.handle])
        if not m.hit or not all(m.words) or "#extra-" in m.id or ":fn:result" in m.id:
            continue
        yield Reading(i, m, [[statement(s) for s in clauses(w)] for w in m.words])


WRITERS = frozenset(("Assignment", "CallResult"))
READS = frozenset(("Copy", "Move"))
LEND = frozenset(("Borrow", "Reservation"))


class Body:
    """Compiler-side identity, placement candidates and independent links."""
    def __init__(self, drawing, raw, targets):
        self.d = drawing
        self.raw = raw
        self.body = raw["body"]
        self.v = raw["vars"]
        self.sites = raw["sites"]
        self.blocks = raw["blocks"]
        self.target = targets
        self.rows = list(inventory(raw))
        self.at = defaultdict(list)
        self.kind = defaultdict(list)
        self.defs = defaultdict(list)
        self.users = defaultdict(list)
        self.pred = defaultdict(set)
        self.events = [r["raw"] for r in self.rows]
        self.reasons = defaultdict(list)
        self.participants = defaultdict(list)
        self.lines = defaultdict(list)
        self.visits = {}
        self.forced = {}
        self.conditions = {}
        self.cyclic = {}
        self.overlays = defaultdict(list)
        self.successors = {}
        self.unplaced = []
        self.addressed = {h:k for h,k in {**drawing.chosen, **getattr(drawing,"temp_bindings",{})}.items()
                          if k.body==self.body}
        self.conclusions = []
        for view in targets:
            m = view.m
            if m.binding:
                if m.binding.body != self.body:
                    continue
                self.participants[m.binding.local].append(view)
            self.lines[m.line].append(view)
            if m.role in ("arrow", "fn"):
                for index,h in enumerate(m.endpoints):
                    if h in self.addressed:
                        self.overlays[index,self.addressed[h].local].append(view)
        for n, row in enumerate(self.rows):
            assert n == row["index"]
            p = self.events[n]
            slot = p["place"]["local"]
            point = loc(p["at"])
            self.at[point].append(n)
            if row["lane"] != "normal":
                continue
            self.kind[p["k"]].append(n)
            if p["k"] in WRITERS:
                self.defs[slot].append(n)
            if p["k"] in READS | LEND | {"ScopeEnd", "DropSite"}:
                self.users[slot].append(n)
        for n, row in enumerate(self.rows):
            if row["rule"] or self.events[n]["k"] not in WRITERS | READS:
                continue
            site = self.at[loc(self.events[n]["at"])]
            if unnamed_value(raw, row, (self.rows[q] for q in site)):
                row.update(rule="C9", detail="all unnamed, no glue, region, pointer or unresolved substitution")
        for b in self.blocks:
            if not b["real"] or b["cleanup"]:
                continue
            for target in b["targets"]:
                if not self.blocks[target[0]]["cleanup"]:
                    self.pred[tuple(target)].add(tuple(b["end"]))

    def site(self, n):
        return self.sites[loc(self.events[n]["at"])]

    def source(self, n, key="callsite"):
        a, z = self.site(n)[key]
        return self.d.source[a:z].decode()

    def peers(self, at, kinds, slot=None):
        if isinstance(kinds, str):
            kinds = (kinds,)
        for n in self.at.get(loc(at), ()):
            e = self.events[n]
            if (self.rows[n]["lane"] == "normal" and e["k"] in kinds
                    and (slot is None or e["place"] == slot)):
                yield n

    def scratch(self, l):
        if not 0 < l < len(self.v):
            return False
        v = self.v[l]
        return not (v["arg"] or v["user"] or v.get("static") or v.get("names") or v.get("guard_ref"))

    def root(self, l):
        return only(q["name"] for q in self.v[l].get("names", ()) if not q["place"]["projection"])

    def reaches(self, origin, end):
        """A single exact definition on every normal history of the use.

        Traversal starts at the use cut, stops at the definition, checks
        the success edge, and rejects any intervening conflicting access.
        Each row in a chain must pass on its own.
        """
        key = origin, end
        if key not in self.visits:
            self.visits[key] = self._reaches(origin, end)
        return self.visits[key]

    def _reaches(self, origin, end):
        p = self.events[origin]
        slot = p["place"]
        start = tuple(p["at"])
        stop = tuple(self.events[end]["at"])
        if start == stop:
            return False
        todo = [stop]
        seen = set()
        arrived = False
        while todo:
            pt = todo.pop()
            if pt in seen:
                continue
            seen.add(pt)
            b, i = pt
            before = [(b, i - 1)] if i else self.pred.get(pt, ())
            if not before or pt == (0, 0):
                return False
            for prev in before:
                if prev == start:
                    if p.get("successor") and list(pt) != p["successor"]:
                        return False
                    arrived = True
                    continue
                for j in self.at.get(loc(prev), ()):
                    e = self.events[j]
                    if e["place"]["local"] != slot["local"]:
                        continue
                    if e["k"] in WRITERS | {"Move", "ScopeEnd", "DropSite"}:
                        return False
                    if e["k"] in LEND and e["kind"] != "Shared":
                        return False
                todo.append(prev)
        return arrived

    def definition(self, n):
        p = self.events[n]["place"]
        l = p["local"]
        if p["projection"] or not self.scratch(l):
            return None
        j = only(self.defs[l])
        if j is not None and self.events[j]["place"] == p and self.reaches(j, n):
            return j
        return None

    def record(self, indices, citations, reason):
        """One conclusion can entail multiple *specific* occurrences."""
        indices = tuple(dict.fromkeys(i for i in indices if i is not None))
        assert indices and citations and all(citations), (self.d.name, indices, reason)
        k = len(self.conclusions)
        for n in indices:
            if not self.rows[n]["rule"]:
                self.reasons[n].append(k)
        self.conclusions.append([indices, citations, reason])

    def prove(self):
        from rv3_replacements import replacements
        replacements(self)
        from rv3_destruction import drops
        drops(self)
        from rv3_invocations import invocations
        invocations(self)
