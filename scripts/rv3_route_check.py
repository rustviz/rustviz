#!/usr/bin/env python3
"""Check ownership routes against the independent rustc event/CFG dump.

The two graphs are built separately. An annotation on a dot is a proposed
join key, never proof that an event occurred. Only visible geometry can
supply a physical edge. No audit results or expected paths are
read. Wording is used solely to check both arm cues *after* matching
a native switch. Ambiguous evidence stays separate from counterexamples.
"""

import argparse
import concurrent.futures
import gzip
import hashlib
import itertools
import json
import math
import re
import sys
import xml.etree.ElementTree as ET
import zlib
from collections import Counter, defaultdict, deque
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import unquote


def encoded(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True, ensure_ascii=False)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def loc(point):
    return f"bb{point[0]}[{point[1]}]"


def cut(point):
    return loc(point) + ("~" + loc(point[2:]) if len(point) == 4 else "")


def location(s):
    return tuple(map(int, re.findall(r"\d+", s)))


def place(p):
    if not p:
        return ""
    result = f"_{p['local']}"
    for op in p["projection"]:
        if op == "deref":
            result = "(*" + result + ")"
        elif not isinstance(op, dict):
            return ""
        elif "downcast" in op:
            result = f"({result}@{op['downcast']})"
        elif "field" in op:
            result += "." + str(op["field"])
        elif "index" in op:
            result += f"[_{op['index']}]"
        elif "constant_index" in op:
            pos = op["constant_index"]
            if not isinstance(pos, dict) or pos.get("from_end"):
                return ""
            result += f"[{pos['offset']}]"
        else:
            return ""
    return result


def prefix(a, b):
    """Is a the same native place as b or a projection prefix?"""
    return a["local"] == b["local"] and b["projection"][:len(a["projection"])] == a["projection"]


def path(graph, start, end, avoid=()):
    if start == end:
        return [start]
    for node, seq in explore(graph, start, lambda v: v == end or v in avoid):
        if node == end:
            return seq
    return []


def explore(graph, start, stop):
    """First stops on all executable paths, with a shortest witness each."""
    todo = deque([start])
    parents = {start: None}
    while todo:
        src = todo.popleft()
        for dst in graph.get(src, ()):
            if dst in parents:
                continue
            parents[dst] = src
            if stop(dst):
                rev = [dst]
                while rev[-1] != start:
                    rev.append(parents[rev[-1]])
                yield dst, rev[::-1]
            else:
                todo.append(dst)


class Machine:
    """The executable, non-cleanup CFG. FalseEdge's imaginary target is
    in checked_targets only. Edges are distinct nodes, including loan ends
    on an edge into a block with multiple incoming edges.
    """
    def __init__(self, body):
        self.key = body["body"]
        self.vars = body["vars"]
        self.sites = body["sites"]
        self.blocks = {b["end"][0]: b for b in body["blocks"]}
        self.on = defaultdict(list)
        self.loans = {a["loan"]: a for a in body["loans"]}
        self.names = defaultdict(list)
        for local, var in enumerate(self.vars):
            for item in var.get("names", ()):
                self.names[item["name"]].append(item["place"])
        for m in body["events"]:
            self.on[tuple(m["at"])].append(m)

        self.excluded = []
        self.fallbacks = []
        self.options = {}
        self.next = {}
        live = {i for i, b in self.blocks.items() if b["real"] and not b["cleanup"]}
        for i in sorted(live):
            b = self.blocks[i]
            end = tuple(b["end"])
            for j in range(end[1]):
                self.next[i, j] = [(i, j + 1)]
            invalid = set(b.get("invalid", ()))
            why = self.exhaustive(b)
            if why:
                invalid.add(b["otherwise"])
            out = self.next[end] = []
            for target in b["checked_targets"]:
                if target not in b["targets"]:
                    self.excluded.append([loc(end), loc(target), "imaginary"])
                    # rustc can name the next pattern candidate as a
                    # FalseEdge target. Record its identity, never
                    # insert the imaginary edge into the path graph.
                    if len(b["targets"]) == 1 and target[0] in live:
                        self.fallbacks.append((end, tuple(target)))
            for target in b["targets"]:
                dest = tuple(target)
                if dest[0] not in live:
                    continue
                if dest[0] in invalid:
                    self.excluded.append([loc(end), loc(dest), why or "rustc-invalid"])
                    continue
                if dest not in out:
                    out.append(dest)
            if len(out) > 1 and "switch" in b:
                self.options[end] = tuple(out)

        # Explicitly split branch edges and any other edge carrying a fact.
        edges = set(self.options)
        for pos, ms in self.on.items():
            if any(m.get("successor") for m in ms):
                edges.add(pos)
        for pos in sorted(edges):
            targets = self.next.get(pos, ())
            for k, dest in enumerate(targets):
                self.next[pos + dest] = [dest]
                targets[k] = pos + dest
        self.reachable = {(0, 0)} if (0, 0) in self.next else set()
        todo = list(self.reachable)
        for src in todo:
            for dst in self.next[src]:
                if dst not in self.reachable:
                    self.reachable.add(dst)
                    todo.append(dst)
        self.options = {n: tuple(self.next[n]) for n in self.options if n in self.reachable}
        self.fallbacks = [(p, q) for p, q in self.fallbacks if p in self.reachable and q in self.reachable]
        self.repeated = {}
        self.back = self.back_edges()
        self.forward = self.next if not self.back else {
            p: [q for q in succ if (p, q) not in self.back] for p, succ in self.next.items()}
        self.memo = {}
        self.last = defaultdict(list)
        self.born = defaultdict(list)
        self.variants = defaultdict(list)
        self.tags = {}
        for at in self.options:
            i, j = at
            bb = self.blocks[i]
            tested = bb.get("tested")
            if tested:
                mg = next((m for k in range(j - 1, -1, -1)
                           for m in self.on.get((i, k), ()) if m.get("place") == tested
                           and m["k"] == "Assignment"), None)
                if mg and mg["op"] == "Discriminant" and mg.get("input") and mg.get("variants"):
                    for v in mg["variants"]:
                        target = dict(bb["switch"]).get(v["tag"], bb["otherwise"])
                        self.variants[place(mg["input"])].append((at, target, v))
                        self.tags.setdefault(at + (target, 0), []).append((mg["input"], v))

        self.writes = defaultdict(list)
        self.uses = defaultdict(list)
        self.ends = defaultdict(list)
        self.exits = sorted(p for p in self.reachable
                            if len(p) == 2 and not self.next[p] and
                            not self.blocks[p[0]].get("targets") and
                            not self.blocks[p[0]].get("checked_targets") and
                            not self.blocks[p[0]].get("callee"))
        for key, site in self.sites.items():
            if "ends_slot" in site and location(key) in self.reachable:
                self.ends[site["ends_slot"]].append(location(key))
        for at, events in self.on.items():
            if at not in self.reachable:
                continue
            for event in events:
                if event.get("imaginary"):
                    continue
                where = event.get("place")
                if where:
                    end = tuple(event.get("successor") or ())
                    if not end or at + end in self.reachable or end in self.next[at]:
                        pos = at + end if at + end in self.reachable else at
                        self.uses[where["local"]].append((pos, event))
                if event["k"] == "Parameter":
                    self.born[event["place"]["local"]].append(at)
                if event["k"] in {"ReferenceBranch", "CallerBoundary"} and event.get("successor") and not event.get("imaginary"):
                    edge = at + tuple(event["successor"])
                    if edge in self.reachable:
                        self.last[event["place"]["local"]].append(edge)
                if event["k"] == "ReferenceLastUse" and not event["also_defines"]:
                    self.last[event["place"]["local"]].append(at)
                if event["k"] in {"CallResult", "Assignment"}:
                    self.writes[event["place"]["local"]].append((at, event["place"]))
                    if not event["place"]["projection"]:
                        self.born[event["place"]["local"]].append(at)

    def exhaustive(self, block):
        if not block.get("switch") or block.get("otherwise") is None:
            return ""
        values = {int(v) for v, _ in block["switch"]}
        if any(n == block["otherwise"] for _, n in block["switch"]):
            return ""
        tested = block.get("tested")
        if not tested or tested["projection"]:
            return ""
        if self.vars[tested["local"]]["ty"] == "bool" and {0, 1} <= values:
            return "bool"
        i, j = block["end"]
        for k in range(j - 1, -1, -1):
            for m in self.on.get((i, k), ()):
                if m["k"] != "Assignment" or m.get("place") != tested:
                    continue
                if m["op"] != "Discriminant" or not m.get("variants"):
                    return ""
                # These are rustc's tag values. Never infer the domain
                # from the source spelling or the number of variants.
                domain = {int(v["tag"]) for v in m["variants"]}
                if domain <= values:
                    return f"discriminant({place(m['input'])}) in {sorted(domain)}"
                return ""
        return ""

    def back_edges(self):
        # A return to a dominator starts another iteration. Never use it
        # to justify an apparently same-pass path or mutually-exclusive pair.
        pred = defaultdict(set)
        for i, block in self.blocks.items():
            if (i, 0) in self.reachable:
                for target in self.next[tuple(block["end"])]:
                    pred[target[2] if len(target) == 4 else target[0]].add(i)
        if not any(s >= t for t, sources in pred.items() for s in sources):
            return set()
        reached = {n[0] for n in self.reachable}
        dom = {n: ({0} if n == 0 else reached.copy()) for n in reached}
        changed = True
        while changed:
            changed = False
            for n in sorted(reached - {0}):
                d = {n} | set.intersection(*(dom[s] for s in pred[n]))
                if d != dom[n]:
                    changed = True
                    dom[n] = d
        return {(p, q) for p, out in self.next.items() for q in out
                if p in self.reachable and len(q) == 2 and q[1] == 0 and q[0] in dom[p[0]]}

    def route(self, a, b):
        if (a, b) not in self.memo:
            self.memo[a, b] = path(self.forward, a, b)
        return self.memo[a, b]

    def iteration(self, a, b):
        if (a, b) not in self.repeated:
            self.repeated[a, b] = path(self.next, a, b) if self.back else []
        return self.repeated[a, b]

    def divergent(self, a, b):
        if self.route(a, b) or self.route(b, a):
            return None
        for at, sides in self.options.items():
            left = [x for x in sides if self.route(x, a)]
            right = [x for x in sides if self.route(x, b)]
            if left and right and set(left).isdisjoint(right):
                return {"switch": loc(at), "left": list(map(cut, self.route(left[0], a))),
                        "right": list(map(cut, self.route(right[0], b)))}
        return None


def tags(node):
    return {part.split("=", 1)[0]: unquote(part.split("=", 1)[1])
            for part in node.get("data-rv-mark", "").split(";") if "=" in part}


def hidden(node, stroke=False):
    style = {k.strip().lower(): v for piece in node.get("style", "").split(";")
             if ":" in piece for k, v in [piece.split(":", 1)]}

    def prop(key):
        return style.get(key, node.get(key, "")).strip().lower().removesuffix("!important").strip()

    if prop("display") == "none" or prop("visibility") in {"hidden", "collapse"}:
        return True
    if stroke and prop("stroke") in {"none", "transparent"}:
        return True
    props = ("opacity", "stroke-opacity", "stroke-width") if stroke else ("opacity",)
    for k in props:
        value = prop(k).removesuffix("px").removesuffix("%")
        if value:
            try:
                if float(value) <= 0:
                    return True
            except ValueError:  # e.g. a CSS custom property
                pass
    return False


def visible(node):
    if not hidden(node):
        yield node
        for child in node:
            yield from visible(child)


def pt(x, y):
    pair = round(float(x), 4), round(float(y), 4)
    if not all(map(math.isfinite, pair)):
        raise ValueError("non-finite geometry")
    return pair


def mid(a, b):
    return pt((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)


def proj(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)
    return t, math.hypot(a[0] + dx * t - p[0], a[1] + dy * t - p[1])


@dataclass(frozen=True)
class Dot:
    id: str
    body: int
    h: str
    name: str
    leg: str
    event: tuple
    effects: tuple
    points: tuple
    notches: tuple
    site: tuple
    at: tuple
    origins: tuple
    text: str
    short: str

    @property
    def point(self):
        return self.points[0]

    @property
    def notch(self):
        return bool(self.notches)

    @classmethod
    def read(cls, node, h, sid, points):
        # A single pointer target can contain a round junction as well
        # as a later, notched terminal. Attach the notch to the actual
        # disk containing it. An unrelated polygon is not a drop.
        notches = []
        for v in visible(node):
            if not v.tag.endswith("polygon"):
                continue
            raw = v.get("points", "").replace(",", " ").split()
            if len(raw) != 6:
                continue
            tri = [pt(raw[i], raw[i+1]) for i in range(0, len(raw), 2)]
            if len(set(tri)) < 3:
                continue
            containing = [p for p in points if all(math.dist(p, q) <= 5.01 for q in tri)]
            if len(containing) == 1:
                notches.append(containing[0])
        tag = tags(node)
        var = node.get("data-rv-var", "")
        event = tuple(node.get("data-rv-event", "").split())
        site = tuple(node.get("data-rv-site", "").split())
        body = tag.get("b", site[0].split(":")[0] if site else "-1")
        return cls(sid, int(body), h, var, tag.get("g", node.get("data-rv-leg", "")),
                   event, tuple(node.get("data-rv-effect", "").split()), tuple(points),
                   tuple(notches),
                   site, tuple(tuple(map(int, x.split("."))) for x in tag.get("at", "").split(",") if x),
                   tuple(node.get("data-rv-origin", "").split()), node.get("data-tooltip-text", ""), node.get("data-tooltip-brief", ""))


@dataclass(frozen=True)
class Segment:
    a: tuple
    b: tuple
    ids: tuple
    leg: str

    def pair(self, other):
        # Miters change lengths, so test parallelism and perpendicular
        # separation before averaging endpoints. Keep perpendicular bevels
        # out of the graph: they are the caps of a rail, not extra paths.
        t, width = proj(other.a, self.a, self.b)
        u, far = proj(other.b, self.a, self.b)
        if abs(width - 3.5) > 0.015 or abs(far - width) > 0.015 or u <= t:
            return False
        if self.leg and other.leg and self.leg != other.leg:
            return False
        x = (self.b[0] - self.a[0], self.b[1] - self.a[1])
        y = (other.b[0] - other.a[0], other.b[1] - other.a[1])
        return abs(x[0] * y[1] - x[1] * y[0]) < 0.01 * (math.hypot(*x) + math.hypot(*y))


class Drawing:
    def __init__(self, svg):
        self.segs = defaultdict(list)
        self.dots = defaultdict(list)
        self.plain = defaultdict(list)
        self.arrows = []
        self.issues = []
        self.counts = Counter()
        self.seen = set()
        self.visit(ET.fromstring(svg))

    def visit(self, node, h="", sid="", leg="", enclosed=False, transformed=False):
        tag = node.tag.rsplit("}", 1)[-1]
        if tag in {"defs", "marker", "clipPath", "pattern", "mask"} or hidden(node):
            return
        transformed |= bool(node.get("transform"))
        h = node.get("data-hash", h)
        sid = node.get("data-rv-id", sid)
        leg = node.get("data-rv-leg", leg)
        kind = node.get("data-rv-kind")
        if kind == "dot":
            points = [pt(c.get("cx"), c.get("cy")) for c in visible(node)
                      if c.get("cx") and float(c.get("r", 0)) > 0]
            if not points or not sid or not h or transformed or sid in self.seen:
                self.issues.append((h, sid, "unlocated-or-duplicate-dot"))
            else:
                self.seen.add(sid)
                self.dots[h].append(Dot.read(node, h, sid, points))
                self.counts["dots"] += 1
            enclosed = True
        elif kind == "arrow":
            self.arrows.append(node)
            enclosed = True
        elif not enclosed and tag == "circle" and h and node.get("cx") and float(node.get("r", 0)) >= 4:
            self.plain[h].append(pt(node.get("cx"), node.get("cy")))
        elif not enclosed and tag == "line" and h and kind != "stop_bar" and not hidden(node, True):
            a = pt(node.get("x1"), node.get("y1"))
            b = pt(node.get("x2"), node.get("y2"))
            if a == b:
                return
            if transformed:
                self.issues.append((h, sid, "unsupported-transform"))
                return
            classes = set(node.get("class", "").split())
            # Paired naked sides are emitted on some reference columns.
            hollow = "hollow" in classes or (not ({"solid", "lent", "dotted"} & classes)
                                            and node.get("data-rv-part", "").startswith("side"))
            self.segs[h].append((hollow, Segment(a, b, (sid,) if sid else (), leg)))
            self.counts["visible_sides"] += 1
        for child in node:
            self.visit(child, h, sid, leg, enclosed, transformed)


class Geometry:
    """Directed centerlines split at visible dots and true junctions.
    A mere crossing, coincident y or an unrelated owner's rail is no link.
    """
    def __init__(self, drawing, h):
        self.lines = []
        self.rejected = []
        self.adj = defaultdict(list)
        self.seg = {}
        self.physical = defaultdict(set)
        self.slots = defaultdict(list)
        for dot in drawing.dots[h]:
            for point in dot.points:
                self.slots[point].append(dot)
        self.plain = drawing.plain[h]
        self.pair(drawing.segs[h])
        points = {p for seg in self.lines for p in (seg.a, seg.b)}
        dots = list(dict.fromkeys([*self.slots, *self.plain]))
        for z in self.lines:
            a, b = z.a, z.b
            low, high = min(a[1], b[1]), max(a[1], b[1])
            ports = [(0.0, a), (1.0, b)]
            for p in points:
                if p == a or p == b or not low - .01 <= p[1] <= high + .01:
                    continue
                where, distance = proj(p, a, b)
                if 0 < where < 1 and distance < .025:
                    ports.append((where, p))
            for p in dots:
                if p == a or p == b or not low - 5 <= p[1] <= high + 5:
                    continue
                where, distance = proj(p, a, b)
                if 0 < where < 1 and distance < 4.95:
                    ports.append((where, p))
            ordered = []
            for _, p in sorted(ports):
                # A painted disk can cover a line endpoint. All segments
                # meeting that disk use its center, never a nearby rail.
                q = min((c for c in dots if math.dist(c, p) < 4.95),
                        default=p, key=lambda c: math.dist(c, p))
                if ordered and q != ordered[-1]:
                    left = ordered[-1]
                    if q not in self.adj[left]:
                        self.adj[left].append(q)
                    self.seg[left, q] = z
                    self.physical[left].add(q)
                    self.physical[q].add(left)
                ordered.append(q)
        self.nodes = set(self.physical) | set(self.slots) | set(self.plain)
        for out in self.adj.values():
            out.sort()

    def pair(self, strokes):
        raw = []
        for hollow, seg in strokes:
            if hollow:
                raw.append(seg)
            else:
                self.lines.append(seg)
        seen = set()
        for i, rail in enumerate(raw):
            if i in seen:
                continue
            candidates = []
            for j in range(i + 1, len(raw)):
                other = raw[j]
                if j in seen or abs(other.a[1] - rail.a[1]) > 14 or abs(other.a[0] - rail.a[0]) > 14:
                    continue
                error = max(math.dist(rail.a, other.a), math.dist(rail.b, other.b))
                if error <= 14 and rail.pair(other):
                    candidates.append((error, j))
            if candidates:
                _, j = min(candidates)
                seen.add(j)
                other = raw[j]
                a, b = mid(rail.a, other.a), mid(rail.b, other.b)
                if a != b:
                    self.lines.append(Segment(a, b, rail.ids + other.ids, rail.leg or other.leg))
            elif math.dist(rail.a, rail.b) > 3.51:
                self.rejected.append(rail)

    def components(self):
        left = self.nodes.copy()
        while left:
            todo = [min(left)]
            left.remove(todo[0])
            for p in todo:
                for q in sorted(self.physical.get(p, set()) & left):
                    left.remove(q)
                    todo.append(q)
            yield todo

    def witness(self, route):
        return {"points": route, "rails": [self.seg[a, b].ids for a, b in zip(route, route[1:])]}


EFFECT = re.compile(
    r"(\w+)@(bb\d+\[\d+\])(?:~(bb\d+\[\d+\]))?(?:\^(bb\d+\[\d+\]))?/(.+)")
ROLES = {
    "Init": {"Assignment", "CallResult", "Parameter"},
    "Repoint": {"Assignment", "CallResult"},
    "Move": {"Move"},
    "Copy": {"Copy"},
    "Borrow": {"Borrow", "Reservation", "Activation"},
    "BorrowEnd": {"LoanEnd"},
    "HoldEnd": {"ReferenceLastUse", "ReferenceBranch", "CallerBoundary"},
    "Drop": {"DropSite"},
    "TempDrop": {"DropSite"},
    "ScopeEnd": {"ScopeEnd"},
    "StorageDead": {"ScopeEnd"},
}
END = {"Drop", "TempDrop", "ScopeEnd", "StorageDead"}


@dataclass
class Fact:
    dot: Dot
    role: str
    token: str
    point: tuple
    pos: tuple
    at: tuple
    native: dict
    subject: dict
    origin: tuple

    @property
    def key(self):
        return self.dot.id, self.point

    @property
    def local(self):
        return self.subject["local"]

    @property
    def notched(self):
        return self.point in self.dot.notches

    @property
    def exit(self):
        # Replacement is on the continuing operation. A later drop on
        # an exit is a different occurrence, even on a combined mark.
        if self.native.get("replace"):
            return False
        return bool(self.origin) or (
            self.role in END and any(e.startswith("exit_path") for e in self.dot.event))

    def evidence(self):
        return {"mark": self.dot.id, "slot": self.point, "cut": cut(self.pos), "token": self.token,
                "event": self.native["k"], "at": loc(self.at), "place": place(self.native["place"]),
                **({"notched": True} if self.notched else {}),
                **({"replace": True} if self.native.get("replace") else {}),
                "subject": place(self.subject), "loan": self.native.get("loan"),
                **({"definitions": self.native["definitions"]} if "definitions" in self.native else {}),
                **({"covers": "whole-parent"} if self.subject.get("whole_only") else {})}


def native_events(machine, token):
    hit = EFFECT.fullmatch(token)
    if not hit:
        return
    role, raw, edge, via, slot = hit.groups()
    at = location(raw)
    if at not in machine.reachable:
        return
    nxt = location(edge) if edge else ()
    origin = location(via) if via else ()
    if origin and (origin not in machine.reachable or not machine.route(origin, at)):
        return
    for m in machine.on.get(at, ()):
        if m["k"] not in ROLES.get(role, ()) or m.get("imaginary") or not m.get("place"):
            continue
        if slot.startswith("_") or slot.startswith("("):
            if place(m["place"]) != slot:
                # A column-level effect can summarize one move from a
                # projected payload, or a field end at its parent's drop.
                base = "_" + str(m["place"]["local"])
                if not ((role in ("Move", "Copy") and slot == base) or
                        (role in END and any(place(p) == slot for p in m.get("glue_paths", ())))):
                    continue
        elif slot.startswith("op"):
            if slot != "op" + str(m.get("ordinal")):
                continue
        elif slot.startswith("loan"):
            identity = re.fullmatch(r"loan(\d+)(:caller)?", slot)
            if not identity:
                continue
            number, caller = int(identity[1]), identity[2]
            if role == "HoldEnd":
                # A caller boundary or reference last-use is keyed by
                # holder. A synthetic caller number is not a rustc loan.
                if caller and not machine.vars[m["place"]["local"]]["arg"]:
                    continue
                if not caller and number in machine.loans and m["place"] != machine.loans[number]["store"]:
                    continue
            elif m.get("loan") is None:
                # No rustc index (e.g. a shared reference into a parameter).
                # Only recover the actual operation at this site, on this
                # exact place. This is never proof of a particular loan end.
                if role != "Borrow" or number in machine.loans or not m.get("store"):
                    continue
            elif m["loan"] != number or caller:
                continue
        elif not (slot == "result" and m["k"] == "CallResult"):
            continue
        successor = tuple(m.get("successor") or ())
        if nxt and successor and successor != nxt:
            continue
        edge_to = nxt or successor
        pos = at
        if edge_to:
            if at + edge_to in machine.reachable:
                pos = at + edge_to
            elif edge_to not in machine.next.get(at, ()):
                continue
        if origin:
            pos = origin
        yield role, at, pos, origin, m


def own_places(machine, var):
    """Recover a native binding, including a visible field when unique."""
    head, *tail = var.split(".")
    name = head.split("@", 1)[0].removeprefix("r#")
    named = machine.names.get(name, [])
    if not named:
        base = name.rstrip("₀₁₂₃₄₅₆₇₈₉")
        if base != name:
            named = machine.names.get(base, [])
    if not tail:
        return named
    found = {}
    for p in named:
        for ms in machine.on.values():
            for m in ms:
                field = m.get("place")
                if not field or not prefix(p, field):
                    continue
                fields = m.get("fields") or []
                if fields[:len(tail)] == tail:
                    depth = 0
                    for k, pr in enumerate(field["projection"]):
                        if isinstance(pr, dict) and "field" in pr:
                            depth += 1
                        if depth == len(tail):
                            sub = {"local": p["local"], "projection": field["projection"][:k+1]}
                            found[place(sub)] = sub
                            break
        if all(key.isdigit() for key in tail):
            sub = {"local": p["local"], "projection": p["projection"] + [{"field": int(k)} for k in tail]}
            if any(m.get("place") and prefix(sub, m["place"])
                   for ms in machine.on.values() for m in ms):
                found[place(sub)] = sub
    if found:
        return list(found.values())
    # A child column can have no separate MIR operations at all (e.g.
    # an opaque product assigned as a whole). Retain the exact parent
    # only. Such a join cannot certify ANY use of an individual field.
    return [dict(p, whole_only=True) for p in named]


def events_on(machine, dot, subjects):
    """Separate receipt/source, lender/holder and path-specific ends.
    A call's operand or another local's cleanup on the mark is not an
    event of this column merely because it shares a line or a tooltip.
    """
    facts = []
    unknown = []
    entry = {"init_ref_param", "init_param"}.intersection(dot.event)
    for subject in subjects:
        if entry or ("acquire" in dot.event and not dot.effects):
            for m in machine.on.get((0, 0), ()):
                if m["k"] == "Parameter" and prefix(m["place"], subject):
                    facts.append(Fact(dot, "Parameter", "Parameter@bb0[0]/" + place(subject),
                                      dot.point, (0, 0), (0, 0), m, subject, ()))

    for token in dot.effects:
        options = list(native_events(machine, token))
        if not options:
            unknown.append(token)
        for role, at, pos, origin, m in options:
            if entry and role in {"Move", "Copy"} and not dot.at:
                continue
            matched = [m["place"]]
            if role in {"Borrow", "BorrowEnd"}:
                borrow = machine.loans.get(m.get("loan"), {})
                if m.get("store") or borrow.get("store"):
                    matched.append(m.get("store") or borrow["store"])
            for subject in subjects:
                if subject.get("whole_only") and (
                        role not in END | {"Init", "Repoint", "Move", "Copy"} or
                        not prefix(m["place"], subject)):
                    continue
                if not any(prefix(subject, p) or (role in END | {"Init", "Repoint", "Move", "Copy"} and prefix(p, subject))
                           for p in matched):
                    continue
                terminal = role in END and (origin or dot.notch) and not m.get("replace")
                point = dot.points[-1] if terminal else dot.point
                facts.append(Fact(dot, role, token, point, pos, at, m, subject, origin))
    if not facts and not dot.effects and len(subjects) == 1:
        facts.extend(structural_anchors(machine, dot, subjects[0]))
    return facts, unknown


def structural_anchors(machine, dot, subject):
    """Recover an unannotated boundary only with a unique independent cut.
    A structural cap on a caller argument is at the unique normal sink.
    No attempt to choose among several exits or among shadow locals.
    """
    local = subject["local"]
    scope = {"owner_go_out_of_scope", "ref_go_out_of_scope", "scope_end"}
    if scope.intersection(dot.event) and not dot.notch:
        deaths = machine.ends[local]
        if len(deaths) == 1:
            at = deaths[0]
            kind, role = "ends_slot", "StorageDead"
        elif ("fn_exit" in dot.origins and not deaths and machine.vars[local]["arg"]
              and len(machine.exits) == 1 and not any("exit_path" in s for s in dot.event)):
            at = machine.exits[0]
            kind, role = "parameter-sink", "ScopeEnd"
        else:
            return
        raw = {"at": at, "k": kind, "place": subject}
        yield Fact(dot, role, kind + "@" + loc(at) + "/" + place(subject),
                   dot.point, at, at, raw, subject, ())
    if "deferred_join" in dot.origins and "acquire" in dot.event and len(dot.at) == 1:
        join = dot.at[0]
        # A common acquire after a branch can be structural when each
        # incoming path initializes the same place. The join must be in
        # the native graph and every entry path must contain a write.
        definitions = {p for p, dst in machine.writes[local] if prefix(dst, subject) and
                       p != join and machine.route(p, join)}
        if (len(definitions) >= 2 and join in machine.reachable and
                not reached_without(machine, (0, 0), join, definitions) and
                any(machine.divergent(x, y) for x, y in itertools.combinations(sorted(definitions), 2))):
            raw = {"at": join, "k": "definition-join", "place": subject,
                   "definitions": sorted(map(loc, definitions))}
            yield Fact(dot, "Init", "definition-join@" + loc(join) + "/" + place(subject),
                       dot.point, join, join, raw, subject, ())


def candidates(machine, dots):
    """Never coalesce distinct repoint/shadow locals on one hash."""
    result = own_places(machine, dots[0].name)
    if result or "." in dots[0].name:
        return result
    # Anonymous temporaries lack a source name. A typed birth or
    # destructor is the first choice of subject. Require a unique local
    # for a move-only temporary, never guess based on the preceding dot.
    seeds, rest = set(), set()
    for dot in dots:
        for token in dot.effects:
            for role, _, _, _, m in native_events(machine, token):
                local = m["place"]["local"]
                if role in {"Init", "Repoint", "TempDrop"}:
                    seeds.add(local)
                elif role in END or role in {"Move", "Copy"}:
                    rest.add(local)
    if not seeds and len(rest) == 1:
        seeds = rest
    return [{"local": i, "projection": []} for i in sorted(seeds)
            if not machine.vars[i].get("names")]


def group_placements(machine, dots):
    subjects = candidates(machine, dots)
    groups = defaultdict(list)
    failures = []
    unbound = []
    for dot in dots:
        facts, unknown = events_on(machine, dot, subjects)
        for fact in facts:
            groups[place(fact.subject)].append(fact)
        if unknown:
            failures.append((dot, unknown))
        if not facts:
            unbound.append(dot)
    return groups, failures, unbound


def sites(facts):
    return list(dict.fromkeys(loc(f.at) for f in facts))


def labels(facts):
    return list(dict.fromkeys(f.dot.id for f in facts))


def dimensions(facts):
    return [{"token": f.token, "slot": f.point, "mark": f.dot.id} for f in facts]


def by_slot(facts):
    result = defaultdict(list)
    for f in facts:
        result[f.key].append(f)
    return result


def by_cut(facts):
    result = defaultdict(list)
    for f in facts:
        result[f.pos].append(f)
    return result


def joins_control(dot):
    return not dot.effects and set(dot.event) <= {"branch", "branch_join", "guard_fail", "loop", "loop_join"}


def arm(dot):
    match = re.fullmatch(r"(.*?)(\d+)\.(\d+)", dot.leg)
    return (match[1] + match[2], int(match[3])) if match else ("", -1)


def brief(seq):
    """Keep every block transition, edge occurrence and both endpoints."""
    return [cut(x) for j, x in enumerate(seq)
            if j == 0 or j == len(seq)-1 or len(x) == 4 or
            seq[j-1][0] != x[0] or seq[j+1][0] != x[0]]


def independent_facts(facts):
    # A scope annotation can repeat the actual destructor's occurrence on
    # a different mark. It does not run the same destructor twice.
    actual = {(f.role, f.at, f.origin) for f in facts if f.dot.notch and f.role in END}
    # A summary on a structural branch join can repeat a move already
    # anchored at the actual operation in the arm. An independent arm
    # occurrence must exist. Aliases remain visible in the proof stream.
    specific = {(f.role, f.pos, place(f.native["place"]), f.native.get("loan")) for f in facts
                if f.at in f.dot.at and not joins_control(f.dot) and
                ("branch_join" not in f.dot.event or f.dot.leg)}
    active = [f for f in facts if (f.dot.notch or (f.role, f.at, f.origin) not in actual)
              and not ("branch_join" in f.dot.event and not f.dot.at and not f.dot.notch and
                       (f.role, f.pos, place(f.native["place"]), f.native.get("loan")) in specific)]
    for f in active:
        if len(f.dot.points) >= 2 and len(f.pos) == 4:
            if any(g.dot == f.dot and g.exit and g.origin == f.pos[2:] for g in active):
                f.point = f.dot.points[-1]
    return active


def observations(geo, facts):
    """First physical occurrence of this owner on each directed route."""
    placed = defaultdict(list)
    for key in by_slot(facts):
        placed[key[1]].append(key)
    arcs = {}
    for here in placed:
        for dest, seq in explore(geo.adj, here, placed.__contains__):
            for a, b in itertools.product(placed[here], placed[dest]):
                arcs[a, b] = seq
    return arcs


def expectations(machine, facts, repeat=False):
    """First actual occurrence of the owner, not the next SVG row."""
    points = by_cut(facts)
    arcs = {}
    for here, group in points.items():
        for dest, seq in explore(machine.next if repeat else machine.forward, here, points.__contains__):
            for a, b in itertools.product(group, points[dest]):
                if a.key == b.key:
                    continue
                # An edge-qualified end and the normal claim about the
                # same cleanup are alternatives, not sequential uses.
                if a.at == b.at and a.role in END and b.role in END:
                    continue
                arcs.setdefault((a.key, b.key), []).append((a, b, seq))
    return arcs


def same_action(a, b):
    if a.role != b.role:
        return False
    if a.role in {"Init", "Repoint", "ScopeEnd", "StorageDead", "Parameter"}:
        return a.subject == b.subject
    return (a.native["place"] == b.native["place"] and
            a.native.get("kind") == b.native.get("kind"))


def paired_effects(machine, a, b, items):
    # A guard such as an or-pattern can lower to two copies of the
    # same sequence (lend, return). Compare the whole operation on
    # each side, not one copy's lend with the other copy's return.
    return all(any(same_action(x, other) and
                   (machine.route(other.pos, y.pos) or machine.route(y.pos, other.pos))
                   and machine.divergent(x.pos, other.pos)
                   for other in items) for x, y in ((a, b), (b, a)))


def reached_without(machine, first, last, avoid):
    return first not in avoid and last not in avoid and path(machine.forward, first, last, avoid)


def cover(machine, start, stops):
    """Do all normal paths from start reach one of the stops?"""
    if start in stops:
        return True
    reached = {start}
    todo = [start]
    parents = defaultdict(set)
    for p in todo:
        out = machine.next.get(p, ())
        if not out:
            return False
        for q in out:
            parents[q].add(p)
            if q not in stops and q not in reached:
                reached.add(q)
                todo.append(q)
    # Least fixed point: a cycle with an exit need not take that exit.
    closed = set(stops)
    done = list(stops)
    for q in done:
        for p in parents[q] - closed:
            if all(dest in closed for dest in machine.next[p]):
                closed.add(p)
                done.append(p)
    return start in closed


def hazard(f):
    if f.role in {"Init", "Repoint"}:
        return "acquire"
    if f.notched and f.role in {"Drop", "TempDrop"}:
        return "drop"
    return ""


def counterpart(machine, event, other, items, branch):
    """A common operation is safe on an alternate only if every path
    to the other event already saw the same operation, or every path
    afterwards must see it. A possible counterpart is insufficient.
    """
    targets = {f.pos for f in items if f.subject == event.subject and hazard(f) == hazard(event)
               and (hazard(event) == "acquire" or f.native["place"] == event.native["place"])
               and machine.route(branch, f.pos) and machine.divergent(event.pos, f.pos)}
    return bool(targets) and (not reached_without(machine, branch, other.pos, targets)
                              or cover(machine, other.pos, targets))


def replacement(machine, items):
    """Every arrival loses the old value. A subset gets a replacement.
    rustc marks the successful Drop as replace and gives its normal
    successor. Select by actual place, never by a reassign caption.
    """
    starts = [f for f in items if f.role in {"Init", "Repoint"}]
    exits = [f for f in items if f.exit and f.native["k"] == "DropSite" and f.native["drop_live"]
             and not f.native["replace"]]
    if not exits or not starts:
        return None
    for a in starts:
        prior = [m for ms in machine.on.values() for m in ms
                 if m["k"] == "DropSite" and m["replace"] and m["drop_live"]
                 and m["place"] == a.native["place"] and tuple(m.get("normal") or ()) == a.at]
        if not prior:
            continue
        sites = {tuple(p["at"]) for p in prior} | {f.at for f in exits}
        for branch in machine.options:
            if (all(machine.route(branch, x) for x in sites) and cover(machine, branch, sites)
                    and all(machine.divergent(f.pos, a.pos) for f in exits)):
                return {"switch": loc(branch), "replacement": a.token, "drops": sorted(map(loc, sites)),
                        "normal": loc(a.at), "exits": [f.token for f in exits]}
    return None


def moved_value(machine, first):
    if first.role != "Move" or first.native.get("copy_type"):
        return None
    moved = first.native["place"]
    if prefix(moved, first.subject):
        return {"why": "whole-move", "moved": place(moved)}
    if prefix(first.subject, moved):
        tail = moved["projection"][len(first.subject["projection"]):]
        if (len(tail) == 2 and isinstance(tail[0], dict) and
                "downcast" in tail[0] and tail[1] == {"field": 0}):
            for at, target, v in machine.variants[place(first.subject)]:
                edge = at + (target, 0)
                if (v["index"] != tail[0]["downcast"] or v["arity"] != 1
                        or v["destructor"] or not machine.route(edge, first.pos)):
                    continue
                return {"why": "sole-payload", "discriminant": cut(edge), "moved": place(moved),
                        "variant": v["index"], "arity": v["arity"], "destructor": v["destructor"]}
    return None


def between(machine, a, b, p):
    return p != a and p != b and machine.route(a, p) and machine.route(p, b)


def vacant(machine, first, second, seq):
    """No intervening access, reborrow, assignment or live destructor.
    A non-productive Drop before replacement is still checked against
    rustc's complete move-path set. No credit from a missing stroke.
    """
    start, end = first.pos, second.pos
    ignored = []
    for p, m in machine.uses[first.local]:
        if not (prefix(first.subject, m["place"]) or prefix(m["place"], first.subject)):
            continue
        if not between(machine, start, end, p):
            continue
        if m["k"] in {"ReferenceBranch", "CallerBoundary", "ScopeEnd"}:
            continue
        if (m["k"] == "DropSite" and m.get("tracked") and not m.get("initialized") and
                m.get("drop_live") is False and m["place"] in m.get("absent", [])):
            ignored.append(loc(p))
            continue
        return None
    return {"no_access": True, "empty_drops": sorted(ignored)}


def inactive_gap(machine, first, second, seq, important):
    """No ownership episode between the previous end and a cap or birth.
    A projected move does not by itself prove absence of its parent.
    Check all feasible corridors, not just the shortest witness in seq.
    """
    birth = (second.role in {"Init", "Repoint"} and second.native["k"] in
             {"Assignment", "CallResult"} and prefix(second.native["place"], first.subject))
    if second.role not in END and not birth:
        return None
    for p, dst in machine.writes[first.local]:
        if (prefix(first.subject, dst) or prefix(dst, first.subject)) and (
                machine.route(first.pos, p) and machine.route(p, second.pos)):
            if (p == first.at and first.role in {"Init", "Repoint"}) or (birth and p == second.at):
                continue
            return None
    # A common Drop terminator does not establish a drop on *every*
    # arrival. Check that the fieldless, destructor-free edge is mandatory
    # between these consecutive effects, keeping other variants visible.
    if second.native["k"] == "DropSite":
        for edge in seq:
            tags = machine.tags.get(edge)
            if (tags and all(p == first.subject and v["empty"] and not v["destructor"] for p, v in tags)
                    and not reached_without(machine, first.pos, second.pos,
                                            (important - {first.pos, second.pos}) | {edge})):
                return {"why": "empty-variant-arrival", "edge": cut(edge),
                        "tags": [v["tag"] for _, v in tags], "target": second.token}
    moved = moved_value(machine, first)
    if moved:
        if birth and (moved["why"] != "whole-move" or not cover(machine, first.pos, {second.pos})):
            return None
        if second.notched and second.native.get("drop_live"):
            if first.native["place"] not in second.native.get("absent", ()):
                return None
        empty = vacant(machine, first, second, seq)
        if empty is None:
            return None
        return dict(moved, at=loc(first.at), target=second.token, intervening_writes=[],
                    next_birth=birth, **empty)
    if birth or second.exit or second.notched or second.role not in {"StorageDead", "ScopeEnd"}:
        return None
    if not machine.vars[first.local].get("ref") or first.subject["projection"]:
        return None
    # Discharge only when a backwards-liveness boundary has ALREADY
    # occurred for each reaching definition. Never reason backwards
    # from a reference's last use in the middle of the disputed gap.
    lasts = set(machine.last[first.local])
    if not lasts:
        return None
    before = []
    ends = set()
    for definition in machine.born[first.local]:
        if not machine.route(definition, first.pos):
            continue
        stops = {x for x in lasts if machine.route(definition, x) and machine.route(x, first.pos)}
        if not stops or reached_without(machine, definition, first.pos, stops):
            return None
        before.append(cut(definition))
        ends.update(stops)
    if not ends:
        return None
    empty = vacant(machine, first, second, seq)
    if empty is None:
        return None
    return {"why": "reference-last-use", "at": loc(first.at), "target": second.token,
            "all_paths_cross": sorted(map(cut, ends)), "from_definitions": sorted(before),
            "intervening_writes": [], **empty}


def left_by_exit(machine, first, second):
    """A copy on an exit's own mark (`return x`, `x?`) ends the value's way there.

    rustc joins the exit with the other ways out only in the cleanup, so its
    graph still leads from the copy to the scope end that they share. Accept
    the mark only if a test separates the copy from a path that stays, that
    path has no use of the value on the copy's line, before or after the test,
    and the two ways share no code but the scope end's own line.
    """
    if (first.role in END or second.role not in END | {"parameter-sink"}
            or not any(e.startswith("exit_path_scope_end") for e in first.dot.event)):
        return None
    line = lambda p: machine.sites.get(loc(p[:2]), {}).get("line")
    here, last = line(first.at), line(second.at)
    if here is None or last is None:
        return None
    def reach(start):
        found, todo = set(start), list(start)
        for p in todo:
            for q in machine.forward.get(p, ()):
                if q not in found:
                    found.add(q)
                    todo.append(q)
        return found

    def code(points):
        return {q for q in points if len(q) == 2 and line(q) not in (None, last)}

    # A test on the line that comes after the copy can still let a path stay:
    # `x + y?`. Its sides must meet again in the function's code, as those of
    # `return if x { a } else { b }` do.
    for at, sides in machine.options.items():
        if line(at) == here and machine.route(first.pos, at) and not code(
                set.intersection(*(reach([x]) for x in sides))):
            return None
    after = reach([first.pos])
    tests = []
    for at, sides in machine.options.items():
        stay = [x for x in sides if not machine.route(x, first.pos)]
        if stay and len(stay) < len(sides):
            tests.append((len(machine.route(at, first.pos)), at, stay))
    # The nearest test first. If every path of its other side meets the copy's
    # way again in the function's code, both leave: go outwards.
    for _, at, stay in sorted(tests):
        others = reach(stay)
        meet = code(after & others)
        if meet:
            if all(cover(machine, x, meet) for x in stay):
                continue
            return None
        for pos, event in machine.uses[first.local]:
            if (event["k"] not in {"Parameter", "Drop", "StorageDead"} and pos != first.pos
                    and line(pos) == here and (pos in others or machine.route(pos, at))):
                return None
        return {"test": loc(at), "stays": sorted(map(cut, stay)), "line": here}
    return None


def arm_cue(machine, facts):
    """Match a simple arm label to a required discriminant edge.
    A known variant name on the wrong side never certifies a label.
    More elaborate HIR cues stay open for the independent review.
    """
    dot = facts[0].dot
    expected = {}
    for edge, matches in machine.tags.items():
        if len(matches) != 1:
            continue
        if all(machine.route(edge, f.pos) and not reached_without(machine, (0, 0), f.pos, {edge})
               for f in facts):
            p, var = matches[0]
            expected.setdefault(var["name"], []).append((cut(edge), place(p)))
    labels = []
    for text in (dot.text, dot.short):
        parts = re.findall(r"(?:^|[.!?] )(?:In the (\w+) arm|When Rust matches (\w+)), ", text)
        shown = [a or b for a, b in parts]
        if (len(re.findall(r"(?:^|[.!?] )(?:In the |When |If |On this path)", text)) != len(parts)
                or len(re.findall(r"\b(?:\w+ arm|Rust matches \w+)\b", text)) != len(parts)):
            shown.append("?")
        labels.append(shown)
    ok = bool(labels[0] and labels[1] and dot.text.startswith(("In the ", "When Rust matches "))
              and dot.short.startswith(("In the ", "When Rust matches ")) and
              len(set(labels[0]+labels[1])) == 1 and len(expected.get(labels[0][0], ())) == 1)
    return {"mark": dot.id, "expected": expected, "shown": labels, "matched": ok}


def straight_column(machine, geo, slots, route, middle):
    """Review an unforked vertical interval only after both path
    obligations have been measured. The independent paint check is
    still required. An explicit branch, acquisition or terminal sharing
    its lane cannot be discharged by a caption.
    """
    if not route or len({x for x, y in route}) != 1 or not middle:
        return None
    if any(len(geo.adj[p]) > 1 or len(geo.physical[p]) > 2 or
           any(d.leg or "branch" in d.event for d in geo.slots[p]) for p in route):
        return None
    cues = []
    for key in middle:
        items = slots[key]
        if any(f.dot.notch or f.exit or f.role in {"Init", "Repoint", "Parameter"} for f in items):
            return None
        cues.append(arm_cue(machine, items))
    return {"case": "arm events on an unforked column", "cues": cues,
            "requires": "independent paint check", "qualified": all(c["matched"] for c in cues)}


class Check:
    def __init__(self, program, panel, compiler, source_sha):
        self.name = program
        self.sha = source_sha
        self.drawing = Drawing(panel["timeline_panel"])
        self.machines = {b["body"]: Machine(b) for b in compiler}
        if len(self.machines) != len(compiler):
            raise ValueError("duplicate compiler body")
        if not self.machines and (self.drawing.dots or self.drawing.segs):
            raise ValueError("drawn program without native evidence")
        self.totals = self.drawing.counts.copy()
        self.totals.update(bodies=len(compiler), columns=len(self.drawing.dots))
        self.out = []
        self.keys = set()
        self.sources = defaultdict(list)
        self.geometries = {}

    def emit(self, family, reason, proof, *, machine=None, h="", facts=(), marks=(), cuts=(),
             start="", end="", owner=None):
        if facts:
            owner = facts[0].subject
            h = facts[0].dot.h
            if machine is None:
                machine = self.machines[facts[0].dot.body]
        subject = {"local": None, "projection": []} if owner is None else dict(owner)
        subject["hash"] = h
        body = machine.key if machine else None
        row = {"family": family, "file": self.name, "body": body, "owner": subject,
               "from": start, "to": end, "marks": list(dict.fromkeys([*marks, *labels(facts)])),
               "cuts": list(dict.fromkeys([*cuts, *sites(facts)])), "reason": reason,
               "proof": proof}
        index = digest(encoded(row).encode())[:24]
        if index not in self.keys:
            self.keys.add(index)
            self.totals[family] += 1
            row["id"] = index
            self.out.append(row)

    def check(self):
        for h, sid, reason in self.drawing.issues:
            self.emit("unplaced", reason, {}, h=h, marks=[sid])
        for machine in self.machines.values():
            self.emit("proof", "cfg", {"excluded": machine.excluded,
                      "iteration_edges": [[cut(p), cut(q)] for p, q in sorted(machine.back)],
                      "cuts": len(machine.reachable), "switches": len(machine.options)},
                      machine=machine)
            self.totals["switches"] += len(machine.options)
            self.totals["back_edges"] += len(machine.back)
        for h in sorted(set(self.drawing.dots) | set(self.drawing.segs)):
            self.column(h)
        self.arrows()
        return {"file": self.name, "source_sha": self.sha, "counts": dict(self.totals),
                "rows": self.out}

    def column(self, h):
        geo = self.geometries[h] = Geometry(self.drawing, h)
        self.totals["rails"] += len(geo.lines)
        for z in geo.rejected:
            self.emit("unplaced", "unpaired-side", {"a": z.a, "b": z.b}, h=h, marks=z.ids)
        placed = set()
        grouped = defaultdict(list)
        for dot in self.drawing.dots[h]:
            if dot.body not in self.machines:
                self.emit("unplaced", "no-body", {"xy": dot.points, "effects": dot.effects,
                          "claimed": dot.body}, h=h, marks=[dot.id])
            else:
                grouped[dot.body, dot.name].append(dot)
        for (body, _), dots in grouped.items():
            machine = self.machines[body]
            groups, failures, unbound = group_placements(machine, dots)
            self.totals["events_without_join"] += sum(len(x[1]) for x in failures)
            for dot in unbound:
                if joins_control(dot):
                    self.totals["control_dots"] += 1
                    continue
                self.emit("unplaced", "no-typed-cut" if dot.effects else "no-event",
                          {"xy": dot.points, "effects": dot.effects, "at": dot.at},
                          machine=machine, h=h, marks=[dot.id])
            for dot, unknown in failures:
                if dot not in unbound:
                    self.emit("proof", "rejected-join", {"tokens": unknown},
                              machine=machine, h=h, marks=[dot.id])
            for claims in groups.values():
                facts = independent_facts(claims)
                if not facts:
                    continue
                self.totals["subjects"] += 1
                if facts[0].subject.get("whole_only"):
                    self.totals["parent_subjects"] += 1
                self.totals["placed_cuts"] += len(by_cut(facts))
                self.totals["placed_slots"] += len(by_slot(facts))
                placed.update(f.point for f in facts)
                self.sources[body, dots[0].name].extend(facts)
                self.emit("proof", "placements", {"facts": [f.evidence() for f in facts],
                          "aliases": [f.evidence() for f in claims if f not in facts]}, facts=facts)
                self.subject(machine, geo, dots, facts)
        for component in geo.components():
            self.totals["components"] += 1
            if placed.isdisjoint(component):
                self.emit("unplaced", "component-without-anchor", {"points": sorted(component)},
                          h=h, marks=[d.id for p in component for d in geo.slots.get(p, ())])

    def subject(self, machine, geo, dots, facts):
        slots = by_slot(facts)
        want = expectations(machine, facts)
        important = set(by_cut(facts))
        seen = observations(geo, facts)
        again = expectations(machine, facts, True) if machine.back else {}
        self.totals["physical_edges"] += len(seen)
        self.totals["mir_edges"] += len(want)
        self.totals["native_pairs"] += sum(map(len, want.values()))
        for (a, b), routes in want.items():
            yes = seen.get((a, b))
            native = [{"first": x.token, "second": y.token, "path": brief(seq)}
                      for x, y, seq in routes]
            proof = {"from": a[1], "to": b[1], "mir": native}
            role, reason = "proof", "realized"
            if yes:
                proof.update(geo.witness(yes))
            else:
                self.totals["raw_missing"] += 1
                proof["outgoing"] = sorted(geo.adj.get(a[1], ()))
                proof["through"] = path(geo.adj, a[1], b[1])
                checks = [inactive_gap(machine, x, y, seq, important) for x, y, seq in routes]
                left = [left_by_exit(machine, x, y) for x, y, _ in routes]
                if not all(checks) and all(left):
                    proof["left"] = left
                    # The count before this rule is `missing` plus this one.
                    self.totals["ended_on_exit"] += 1
                    reason = "ended-on-exit"
                elif all(checks):
                    proof["inactive"] = checks
                    reason = ("inactive-to-next-birth" if all(r.get("next_birth") for r in checks)
                              else "inactive-to-scope")
                else:
                    role = "missing"
                    reason = "intervening-event" if proof["through"] else "unconnected-neighbors"
                    midpoints = set(proof["through"][1:-1])
                    arm_review = straight_column(machine, geo, slots, proof["through"],
                                                 [k for k in slots if k[1] in midpoints])
                    if arm_review:
                        proof.update(review=arm_review, raw={"family": role, "reason": reason})
                        if arm_review["qualified"]:
                            role, reason = "cosmetic", arm_review["case"]
            self.emit(role, reason, proof, facts=slots[a] + slots[b], start=a[0], end=b[0])
        for (a, b), trace in seen.items():
            if (a, b) in want:
                continue
            self.totals["raw_unsupported"] += 1
            pa, pb = slots[a], slots[b]
            proof = geo.witness(trace)
            proof["first"] = [cut(f.pos) for f in pa]
            proof["second"] = [cut(f.pos) for f in pb]
            via = [(x, y, machine.route(x.pos, y.pos)) for x, y in itertools.product(pa, pb)]
            actual = [s for x, y, s in via if s]
            if any(x.pos == y.pos and (x.token == y.token or same_action(x, y))
                   for x, y, _ in via):
                proof["shared"] = sorted({cut(x.pos) for x, y, _ in via if x.pos == y.pos})
                self.emit("proof", "same-occurrence", proof, facts=pa + pb, start=a[0], end=b[0])
                continue
            if any(x.role == "Parameter" and y.at == x.at and y.role != "Parameter"
                   for x, y in itertools.product(pa, pb)):
                self.emit("proof", "entry-operand", proof, facts=pa + pb, start=a[0], end=b[0])
                continue
            if (a, b) in again:
                proof["next_iteration"] = brief(again[a, b][0][2])
                self.emit("proof", "iteration", proof, facts=pa + pb, start=a[0], end=b[0])
                continue
            if actual:
                proof["intervening"] = brief(min(actual, key=len))
                proof["omitted"] = [d.evidence() for d in facts
                                    if d.pos in min(actual, key=len)[1:-1]]
            elif (machine.back and not any(machine.divergent(x.pos, y.pos) for x, y, _ in via)
                  and any(machine.iteration(x.pos, y.pos) for x, y, _ in via)):
                proof["next_iteration"] = brief(next(machine.iteration(x.pos, y.pos) for x, y, _ in via
                                                      if machine.iteration(x.pos, y.pos)))
                self.emit("unplaced", "iteration-order", proof, facts=pa + pb, start=a[0], end=b[0])
                continue
            else:
                proof["excluded"] = machine.excluded
            role, reason = "unsupported", "skips-event" if actual else "no-executable-path"
            if not actual:
                disjoint = next((d for x, y, _ in via if (d := machine.divergent(x.pos, y.pos))), None)
                arm_review = straight_column(machine, geo, slots, trace, [a, b]) if disjoint else None
                if arm_review:
                    proof.update(review=arm_review, switch=disjoint, raw={"family": role, "reason": reason})
                    if arm_review["qualified"]:
                        role, reason = "cosmetic", arm_review["case"]
            self.emit(role, reason, proof,
                      facts=pa + pb, start=a[0], end=b[0])
        for (a, b), routes in again.items():
            if (a, b) not in want and (a, b) not in seen:
                self.emit("unplaced", "next-iteration", {"path": brief(routes[0][2])},
                          facts=slots[a]+slots[b], start=a[0], end=b[0])
        self.merged(machine, geo, slots, seen)
        self.controls(machine, geo, dots, facts)

    def merged(self, machine, geo, slots, seen):
        common = {}
        for key, items in slots.items():
            witnesses = []
            paired = []
            neutral = []
            for a, b in itertools.combinations(items, 2):
                if a.pos == b.pos:
                    continue
                proof = machine.divergent(a.pos, b.pos)
                if not proof:
                    continue
                proof.update(a=a.token, b=b.token)
                hazards = [(x, y) for x, y in ((a, b), (b, a)) if hazard(x)]
                if hazards:
                    branch = location(proof["switch"])
                    unmatched = [x.token for x, y in hazards if not counterpart(machine, x, y, items, branch)]
                    if unmatched:
                        proof["unmatched"] = unmatched
                        witnesses.append(proof)
                    else:
                        paired.append(proof)
                elif paired_effects(machine, a, b, items):
                    paired.append(proof)
                else:
                    neutral.append(proof)
            if not paired and not witnesses and not neutral:
                continue
            self.totals["raw_merged_slots"] += 1
            proof = {"point": key[1], "pairs": witnesses, "same_operation": paired,
                     "other_pairs": neutral}
            repl = replacement(machine, items)
            if not witnesses:
                family, reason = "proof", ("distinct-unnotched-alternatives" if neutral
                                           else "same-use-alternatives")
            elif repl:
                family, reason = "cosmetic", "merged event before exit"
                proof["replacement"] = repl
                common[key] = repl
            else:
                family, reason = "merged", "exclusive-effects"
            self.emit(family, reason, proof, facts=items, start=key[0], end=key[0])
        # If a path-specific terminal itself is used as the continuation
        # junction, a reader cannot tell which outgoing branch it belongs to.
        for (a, b), trace in seen.items():
            if a in common:
                continue
            for first in slots[a]:
                if not first.exit or not first.notched:
                    continue
                for second in slots[b]:
                    w = machine.divergent(first.pos, second.pos)
                    if w and not (hazard(first) and counterpart(
                            machine, first, second, slots[a], location(w["switch"]))):
                        w.update(geo.witness(trace))
                        self.emit("merged", "terminal-as-junction", w, facts=[first, second],
                                  start=a[0], end=b[0])
                        break
                else:
                    continue
                break

    def controls(self, machine, geo, dots, facts):
        pending = defaultdict(list)
        for target in dots:
            dest_group, dest_arm = arm(target)
            if not dest_group:
                continue
            if "conditional_release" in target.event:
                direct = [f for f in facts if f.dot == target and f.role == "BorrowEnd" and
                          len(f.pos) == 4 and f.at in machine.options]
                for release in direct:
                    # One switch short-circuits directly to this release.
                    # A later call may be followed by a second switch
                    # which also reaches that destination. It must land
                    # *below* the direct-only release, before the arm join.
                    dest = release.pos[2:]
                    for source in facts:
                        if (source.role != "BorrowEnd" or source.native.get("loan") != release.native.get("loan")
                                or arm(source.dot)[0] != dest_group or arm(source.dot)[1] == dest_arm
                                or not machine.route(release.at, source.pos)):
                            continue
                        pending[source.key, target, dest, release.token].append((source, release))
            # A later arm may have only its structural entry, with
            # no operation of this owner. A typed event there already
            # has its own reachability obligation in subject().
            bare = (target.event == ("branch_join",) and not target.effects and
                    not any(arm(f.dot) == (dest_group, dest_arm) for f in facts))
            if "guard_fail" in target.event or bare:
                anchored = False
                attempts = []
                for source in facts:
                    group, index = arm(source.dot)
                    if group != dest_group or index >= dest_arm or source.role not in {"BorrowEnd", "Borrow", "HoldEnd"}:
                        continue
                    # A guarded arm and a later attempt of the *same*
                    # pattern need not have two different discriminant
                    # inputs. Look for a native candidate whose test
                    # dominates this occurrence, and prove a separate
                    # EXECUTABLE route from the occurrence to it.
                    targets = [q for p, q in machine.fallbacks if index + 1 == dest_arm
                               and machine.route(p, source.pos) and not machine.route(q, source.pos)
                               and not reached_without(machine, (0, 0), source.pos, {p})
                               and machine.route(source.pos, q)]
                    if not targets and not bare:
                        targets = [q for p, edges in machine.options.items() if machine.route(p, source.pos)
                                   for edge in edges for q in [edge[2:]]
                                   if not machine.route(q, source.pos) and machine.route(source.pos, q)
                                   and any(machine.route(other, source.pos) for other in edges if other != edge)]
                    attempts.extend(loc(q) for q in targets)
                    if len(set(targets)) == 1:
                        pending[source.key, target, targets[0], None].append((source, None))
                        anchored = True
                if not anchored and (not bare or attempts) and not any(f.dot == target for f in facts):
                    self.emit("unplaced", "guard-destination",
                              {"point": target.point, "candidates": sorted(set(attempts))},
                              machine=machine, owner=facts[0].subject, h=target.h, marks=[target.id])
        for (_, target, dest, _), candidates in pending.items():
            self.control_route(machine, geo, candidates, target, dest)

    def control_route(self, machine, geo, candidates, target, dest):
        witnesses = []
        sources = []
        for source, release in candidates:
            seq = machine.route(source.pos, dest)
            # A third test in an && chain can fail, too. The other
            # side need only have *some* continuation without dest.
            # Require an executable alternative and keep its path.
            alternatives = []
            for i, p in enumerate(seq[:-1]):
                if p not in machine.options:
                    continue
                for q in machine.options[p]:
                    if seq[i+1] == q or cover(machine, q, {dest}):
                        continue
                    # Leave a concrete distinct branch witness. Do not
                    # infer a bypass merely from a different successor.
                    side = next((s for n, s in explore(machine.forward, q,
                                 lambda x: x == dest or not machine.forward.get(x))
                                 if n != dest), [])
                    if side:
                        alternatives.append((p, side))
            if alternatives:
                branch, side = alternatives[-1]
                witnesses.append({"token": source.token, "path": brief(seq),
                                  "switch": loc(branch), "alternate": brief(side)})
                sources.append(source)
        if not sources:
            return
        source = sources[0]
        if release:
            targets, queue = set(), [target.point]
            for p in queue:
                for q in geo.adj.get(p, ()):
                    if q in targets or q == target.point:
                        continue
                    # The common arm join is not an arrival into
                    # the skipped arm. The directed bridge must touch
                    # its interior on the far side of the release.
                    if any("branch_join" in dot.event and dot.leg != target.leg
                           for dot in geo.slots.get(q, ())):
                        continue
                    if q[0] == p[0] == target.point[0] and q[1] > target.point[1]:
                        targets.add(q)
                        queue.append(q)
            trace = next((way for q, way in explore(geo.adj, source.point,
                          lambda x: x == target.point or x in targets) if q in targets), [])
        else:
            targets = {target.point}
            trace = path(geo.adj, source.point, target.point)
        proof = {"path": witnesses[0]["path"], "switch": witnesses[0]["switch"],
                 "witnesses": witnesses, "source": source.point,
                 "targets": sorted(targets), "destination": loc(dest)}
        if release:
            proof["direct_only"] = release.token
        else:
            proof["candidates"] = [loc(p) for p, q in machine.fallbacks if q == dest and
                                   any(machine.route(p, f.pos) for f in sources)]
        if trace:
            proof.update(geo.witness(trace))
        self.totals["arm_transitions"] += 1
        self.emit("proof" if trace else "missing", "short-circuit" if release else "guard-to-arm",
                  proof, facts=sources + ([release] if release else []), marks=[source.dot.id, target.id],
                  cuts=[w["switch"] for w in witnesses] + [loc(dest)], start=source.dot.id, end=target.id)

    def arrows(self):
        names = {(d.body, d.name) for dots in self.drawing.dots.values() for d in dots}
        for arrow in self.drawing.arrows:
            role = arrow.get("data-rv-event", "").capitalize()
            if role not in {"Move", "Copy"}:
                continue
            body = int(tags(arrow).get("b", "-1"))
            origin, dest = arrow.get("data-rv-var"), arrow.get("data-rv-to")
            refs = self.sources.get((body, origin), ())
            receivers = self.sources.get((body, dest), ())
            arrow_id = arrow.get("data-rv-id")
            self.totals["all_transfers"] += 1
            if (body, origin) not in names or (body, dest) not in names or origin == dest:
                self.totals["outside_two_columns"] += 1
                continue
            self.totals["transfer_arrows"] += 1
            if not refs or not receivers or body not in self.machines:
                self.totals["unresolved_transfers"] += 1
                self.emit("unplaced", "missing-transfer-anchor",
                          {"source": origin, "destination": dest, "claimed": body},
                          machine=self.machines.get(body), marks=[arrow_id])
                continue
            machine = self.machines[body]
            # Match the source operand twice, including a receiving
            # assignment at the actual transfer site. The parent owner's
            # own transfer often abbreviates the downcast payload place.
            to_sites = set(arrow.get("data-rv-to-site", "").split())
            from_sites = set(arrow.get("data-rv-from-site", "").split())
            pairs = {}
            for recv in receivers:
                if recv.role not in {"Init", "Repoint"}:
                    continue
                if to_sites and to_sites.isdisjoint(recv.dot.site):
                    continue
                tokens = set(recv.dot.effects)
                if recv.native["k"] == "Assignment":
                    tokens.update(arrow.get("data-rv-effect", "").split())
                for token in sorted(tokens):
                    for kind, at, _, _, raw in native_events(machine, token):
                        if at != recv.at or kind != role:
                            continue
                        for src in refs:
                            if src.role == role and src.at == at and src.native["place"] == raw["place"]:
                                pairs[src.key, recv.key] = (src, recv)
            if len(pairs) > 1 and from_sites:
                specific = {k: v for k, v in pairs.items() if not from_sites.isdisjoint(v[0].dot.site)}
                if specific:
                    pairs = specific
            if len(pairs) != 1:
                self.totals["unresolved_transfers"] += 1
                self.emit("unplaced", "ambiguous-transfer", {"matches": len(pairs),
                          "source": origin, "destination": dest}, machine=machine, marks=[arrow_id])
                continue
            src, recv = next(iter(pairs.values()))
            start = arrow_tail(arrow)
            self.totals["placed_transfers"] += 1
            if start is None:
                self.emit("unplaced", "missing-tail", {}, facts=[src, recv], marks=[arrow_id])
                continue
            proof = {"tail": start, "move": src.evidence(), "receipt": recv.evidence()}
            role_kind, reason = "proof", "transfer"
            if math.dist(src.point, start) > 7.0:
                geo = self.geometries[src.dot.h]
                common = [p for p in geo.slots if math.dist(p, start) <= 7.0 and p != src.point]
                split = None
                for q in common:
                    for f in refs:
                        if f.point != q:
                            continue
                        for p, edges in machine.options.items():
                            if (machine.route(f.pos, p) and machine.route(p, src.pos) and
                                    any(not machine.route(x, src.pos) for x in edges)):
                                split = p
                                proof.update(common=f.evidence(), switch=loc(p),
                                             prefix=brief(machine.route(f.pos, src.pos)),
                                             bypass=[cut(x) for x in edges if not machine.route(x, src.pos)])
                                break
                        if split:
                            break
                if split:
                    role_kind, reason = "merged", "transfer-before-switch"
                else:
                    role_kind, reason = "unplaced", "tail-outside-source"
            self.emit(role_kind, reason, proof, facts=[src, recv], marks=[arrow_id],
                      start=arrow_id, end=src.dot.id)


def arrow_tail(arrow):
    for node in visible(arrow):
        if hidden(node, True):
            continue
        tag = node.tag.rsplit("}", 1)[-1]
        if tag == "line" and node.get("x1"):
            return pt(node.get("x1"), node.get("y1"))
        if tag == "polyline":
            pair = node.get("points", "").replace(",", " ").split()
            if len(pair) >= 2:
                return pt(pair[0], pair[1])
        if tag == "path" and node.get("d"):
            match = re.match(r"\s*M\s*([+-]?[\d.]+)[, ]+([+-]?[\d.]+)", node.get("d"))
            if match:
                return pt(match[1], match[2])
    return None


def inspect_program(program, panel, compiler, source_sha):
    """Importable interface. Accept decoded .z dict and .rustc body dicts."""
    return Check(program, panel, list(compiler), source_sha).check()


GATING = ("missing", "unsupported", "merged", "unplaced")
FAMILIES = GATING + ("cosmetic",)


def inspect_one(arg):
    root, rel, sha = arg
    row = {"file": rel, "source": sha}
    try:
        stem = root / "panels" / rel
        data = Path(str(stem) + ".z").read_bytes()
        native = Path(str(stem) + ".rustc").read_bytes()
        panel = json.loads(zlib.decompress(data))
        row.update(panel=digest(data), rustc=digest(native),
                   timeline=digest(panel["timeline_panel"].encode()))
        bodies = [json.loads(line) for line in zlib.decompress(native).splitlines() if line.strip()]
        if not bodies and "data-rv-kind=\"dot\"" in panel["timeline_panel"]:
            raise ValueError("empty compiler evidence for drawn program")
        result = inspect_program(rel, panel, bodies, sha)
        return row, result
    except Exception as e:
        row["error"] = type(e).__name__ + ": " + str(e)
        return row, None


def frame(root, selected):
    path = root / "sources.tsv"
    sources = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        sha, name = line.split("\t")
        if (not re.fullmatch("[0-9a-f]{64}", sha) or not name or Path(name).is_absolute()
                or ".." in Path(name).parts or name in sources):
            raise ValueError("invalid or duplicate source " + repr(name))
        sources[name] = sha
    if not sources:
        raise ValueError("empty sources.tsv")
    if selected and set(selected) - sources.keys():
        raise ValueError("program absent from frame " + repr(sorted(set(selected) - sources.keys())))
    return digest(path.read_bytes()), [(root, n, sources[n]) for n in sorted(set(selected or sources))]


def write_results(args, sha, inputs, results):
    import contextlib
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    keys = ["file", "source", "panel", "rustc", "timeline", "bodies", "columns", "dots",
            "placed_slots", "mir_edges", "physical_edges", *FAMILIES, "proof", "error"]
    count = Counter({k: 0 for k in FAMILIES})
    by_program = Counter({k: 0 for k in FAMILIES})
    reasons = defaultdict(Counter)
    errors = []
    with contextlib.ExitStack() as stack:
        def sink(name):
            return stack.enter_context((out / name).open("w", encoding="utf-8", newline="\n"))

        ledger = {k: sink(k + ".jsonl") for k in FAMILIES}
        proof = stack.enter_context(gzip.GzipFile(filename=str(out / "proof.jsonl.gz"),
                                                 mode="wb", compresslevel=5, mtime=0))
        programs = sink("programs.tsv")
        programs.write("\t".join(keys) + "\n")
        for i, (info, result) in enumerate(results, 1):
            if result is None:
                errors.append(info)
                print("warning:", info["file"], info["error"], file=sys.stderr)
            else:
                count.update(result["counts"])
                info.update(result["counts"])
                for family in FAMILIES:
                    by_program[family] += bool(info.get(family))
                for item in result["rows"]:
                    kind = item["family"]
                    reasons[kind][item["reason"]] += 1
                    if kind == "proof":
                        proof.write((encoded(item) + "\n").encode())
                    else:
                        ledger[kind].write(encoded(item) + "\n")
            programs.write("\t".join(str(info.get(key, "" if key == "error" else 0))
                                      .replace("\t", " ").replace("\n", " ") for key in keys) + "\n")
            if i % 500 == 0:
                print(f"{i}/{len(inputs)} programs, {len(errors)} errors", file=sys.stderr, flush=True)
    summary = {"format": 1, "sources_sha": sha, "programs": len(inputs), "incomplete": len(errors),
               "counts": dict(count), "files": dict(by_program), "by_reason": reasons, "errors": errors}
    (out / "counts.json").write_text(json.dumps(summary, sort_keys=True, indent=2) + "\n", encoding="utf-8")
    print(encoded({k: v for k, v in summary.items() if k not in {"by_reason", "errors"}}))
    if errors:
        return 2
    if count["unplaced"]:
        print(f'warning: {count["unplaced"]} unresolved placements on '
              f'{by_program["unplaced"]} programs; see unplaced.jsonl', file=sys.stderr)
    return int(args.strict and any(count[k] for k in GATING))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--root", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--program", action="append")
    p.add_argument("--jobs", type=int, default=1)
    p.add_argument("--strict", action="store_true",
                   help="exit 1 for any finding or unresolved placement, 2 for invalid inputs")
    args = p.parse_args()
    if args.jobs < 1:
        p.error("--jobs must be positive")
    try:
        sha, inputs = frame(args.root, args.program)
    except (ValueError, OSError) as e:
        p.error(str(e))
    if args.jobs == 1:
        return write_results(args, sha, inputs, map(inspect_one, inputs))
    # Bounded batches keep a single slow program from buffering the frame.
    with concurrent.futures.ProcessPoolExecutor(max_workers=args.jobs) as pool:
        def run():
            size = 12 * args.jobs
            for i in range(0, len(inputs), size):
                yield from pool.map(inspect_one, inputs[i:i+size])
        return write_results(args, sha, inputs, run())


if __name__ == "__main__":
    sys.exit(main())
