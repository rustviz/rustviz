"""Evidence shared by independent adjudicators.

The original inspector records compiler events before constructing the
product. We need the position and endpoints that were drawn and the claim
under dispute. Never load the product ledger, routes or lifetime analysis.
"""

import copy, gzip, json, re
from pathlib import Path
from collections import defaultdict
from dataclasses import dataclass, replace
from functools import cached_property


def variant(d):
    if isinstance(d, str):
        return d
    return next(iter(d or {}), "")


def simple(ty):
    """Canonical short paths and erased lifetimes from the compiler dump."""
    return re.sub(r"\b(?:\w+::)+(?=\w+)", "", re.sub(r"'(?:\?\d+|_)\s*", "", ty))


def prefix(p, q):
    return (
        p["local"] == q["local"]
        and q["projection"][: len(p["projection"])] == p["projection"]
    )


def key(p):
    return p["local"], json.dumps(
        p["projection"], sort_keys=True, separators=(",", ":")
    )


def has(ep, body, place):
    if not isinstance(ep, dict) or "Column" not in ep:
        return False
    c = ep["Column"]
    return c["body"] == body and place in c["places"]


def name_id(label):
    return label.replace(" ", "_")


def raw_id(name):
    return re.sub(r"@b\d+_p\d+$", "", name)


class Body:
    def __init__(self, raw, source):
        self.id = raw["body"]
        self.raw = raw
        self.src = source
        self.vars = raw["vars"]
        self.events = raw["events"]
        self.by_point = defaultdict(list)
        self.by_place = defaultdict(list)
        self.real = {}
        self.next_block = {}
        for b in raw["blocks"]:
            self.real[b["end"][0]] = b["real"] and not b["cleanup"]
            self.next_block[b["end"][0]] = b
        for e in self.events:
            self.by_point[tuple(e["at"])].append(e)
            if e.get("place"):
                self.by_place[key(e["place"])].append(e)

    def site(self, at):
        return self.raw["sites"]["bb%d[%d]" % tuple(at)]

    def line(self, at):
        return self.site(at)["line"]

    def span(self, at):
        start, end = self.site(at)["callsite"]
        return self.src[:start].count(b"\n") + 1, self.src[:end].count(b"\n") + 1

    def code(self, at):
        start, end = self.site(at)["callsite"]
        return self.src[start:end].decode(errors="replace")

    def active(self, at):
        return self.real.get(at[0], False)

    def after(self, at):
        b, stmt = at
        block = self.next_block[b]
        if stmt < block["end"][1]:
            return [(b, stmt + 1)]
        return [tuple(n) for n in block["targets"] if self.active(n)]

    def matching(self, k, place):
        return [
            e
            for e in self.by_place.get(key(place), ())
            if e["k"] == k and self.active(e["at"])
        ]

    def variable(self, p):
        i = p["local"]
        if i < 0 or i >= len(self.vars):
            return None
        return self.vars[i]


class Page:
    def __init__(self, root, k, source):
        doc = json.load(gzip.open(root / "pages" / (k + ".json.gz")))
        self._timeline = doc["timeline_panel"]
        cs = doc["checks"]
        src = Path(source).read_bytes()
        self.bodies = {b["body"]: Body(b, src) for b in cs["rustc"]}
        for b in self.bodies.values():
            b.captures = []
        for outer in self.bodies.values():
            for e in outer.events:
                agg = e.get("aggregate") or {}
                if (
                    agg.get("kind") == "closure"
                    and agg.get("owner") in self.bodies
                    and outer.active(e["at"])
                ):
                    self.bodies[agg["owner"]].captures.append((outer, e))
        m = cs["marks"]
        self.mark = {}
        self.ambiguous = set()
        for label, num in m["elements"]:
            mid = label.replace(chr(57344), "")
            if mid in self.mark and self.mark[mid] != m["list"][num]:
                self.ambiguous.add(mid)
            self.mark[mid] = m["list"][num]

    @cached_property
    def landings(self):
        from landing import positions

        return positions(self._timeline)

    def question(self, i, rec, r):
        mid = r["id"]
        if mid in self.ambiguous or mid not in self.mark:
            return
        m = self.mark[mid]
        b = m["body"]
        if b not in self.bodies:
            return
        ix = r.get("translated_index")
        if ix is None:
            if r["kind"] != "arrow" or len(r["page"]) != 1:
                return
            statement = r["page"][0]
        else:
            statement = r["translated"][ix]
        c = statement.get("claim", {})
        if not isinstance(c, dict) or len(c) != 1:
            return
        tag, v = next(iter(c.items()))
        if not isinstance(v, dict):
            return
        return Question(
            i,
            rec[1],
            r["cause"],
            r["form"],
            r["kind"],
            mid,
            tag,
            v,
            statement.get("when"),
            m["on"],
            m.get("to"),
            m["rows"],
            self.bodies[b],
            (
                self.landings.get(mid)
                if ":arrow:" in mid and tag == "BorrowEnds"
                else None
            ),
        )


@dataclass(frozen=True)
class Question:
    index: int
    group: str
    why: str
    form: str
    kind: str
    mid: str
    tag: str
    value: dict
    when: object
    start: object
    end: object
    rows: list
    b: Body
    landing: object = None

    @property
    def row(self):
        return self.rows[0]

    def change(self, **fields):
        return replace(self, **fields)

    def with_value(self, **fields):
        return replace(self, value=dict(self.value, **fields))

    def shift(self):
        return replace(
            self, rows=[0, 0], mid=re.sub(r"@L\d+(?:-\d+)?", "@L0", self.mid)
        )

    def arrow(self):
        return ":arrow:" in self.mid

    def ids(self, function=False):
        sides = self.mid.split("@L")[0]
        if (
            not (self.arrow() or function and ":fn:" in self.mid)
            or not isinstance(self.end, dict)
            or "Column" not in self.end
        ):
            return False

        def fits(ep, s):
            if not isinstance(ep, dict):
                return False
            label = ep["Column"]["label"] if "Column" in ep else ep.get("Function")
            return label is not None and name_id(label) == raw_id(s)

        # A type can include an angle bracket. Try all separators.
        return any(
            fits(self.start, sides[:j]) and fits(self.end, sides[j + 1 :])
            for j, ch in enumerate(sides)
            if ch == ">"
        )
