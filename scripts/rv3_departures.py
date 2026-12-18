"""Resolve a physical exit independently from the terminator's scope span.

A single scope can end after a successful tail expression or any of
several returns. Walk back to the actual assignments to the return slot.
Don't let a certificate for one origin close all the other histories.
"""
from bisect import bisect_right
from collections import defaultdict
from dataclasses import dataclass

from rv3_inventory import loc


@dataclass(frozen=True)
class Departure:
    write: tuple
    span: tuple
    line: int
    residual: bool


class Routes:
    def __init__(self, drawing, raw):
        self.d = drawing
        self.raw = raw
        self.body = raw["body"]
        self.sources = {}
        self.prev = defaultdict(set)
        self.cache = {}
        self.stops = defaultdict(list)
        self.breaks = defaultdict(list)
        jumps = {jump[:2]:jump for jump in drawing.hir["jump"] if
                 jump[4]==self.body and jump[-1]=="break" and
                 any(loop[4:6]==(self.body,jump[6]) and
                     loop[0] < jump[0] < jump[1] < loop[1] for loop in drawing.hir["cycle"])}
        for bb, data in enumerate(raw["blocks"]):
            if data["real"] and not data["cleanup"]:
                for k, _ in data["targets"]:
                    if k not in data.get("invalid", ()) and not raw["blocks"][k]["cleanup"]:
                        self.prev[k].add(bb)
        for op in raw["events"]:
            if (jumps and op["k"]=="Assignment" and op["op"]=="Use"
                    and op["unit"] and op["constant"] and not op["place"]["projection"]):
                site = raw["sites"][loc(op["at"])]
                jump = jumps.get(tuple(site["span"]))
                if jump and not site["macros"] and site["span"]==site["callsite"]:
                    self.breaks[op["at"][0]].append((op["at"][1],jump))
            if (op["k"] not in ("Assignment", "CallResult") or
                    op["place"] != dict(local=0, projection=[])):
                continue
            point = tuple(op["at"])
            block = raw["blocks"][point[0]]
            if not block["real"] or block["cleanup"]:
                continue
            residual = op["k"] == "CallResult" and block.get("lang") == "FromResidual"
            marker = "question" if residual else "leave"
            site = raw["sites"][loc(point)]
            a, z = site["callsite"]
            labels = [(x, y, start, end) for x, y, start, end, owner in drawing.hir[marker]
                      if owner == self.body and x <= a < z <= y]
            origin = None
            if labels:
                x, y, start, end = min(labels, key=lambda l: l[1] - l[0])
                origin = Departure(point, (x, y), end if residual else start, residual)
            self.sources[point] = origin
            self.stops[point[0]].append(point[1])
        self.forced = {}
        self.conditions = {}
        self.failures = {}
        for rec in drawing.hir["failure"]:
            if rec[4] == self.body:
                self.failures[f"{rec[5]}.0"] = rec
        self.lowered = {f"{r[5]}.{r[6]}": r for r in drawing.hir["lowered"] if r[4] == self.body}
        self.scopes = {key: leg for (b, key), leg in drawing.legs.items() if b == self.body}
        # For while, the lane carries the HIR id of Loop and the
        # leg spans come from its desugared test. Require the *same*
        # whole expression and the synthetic break to this Loop.
        for a,z,lo,hi,owner,node,*_ in drawing.hir["cycle"]:
            if owner!=self.body or not any(
                    r[:5]==(a,z,lo,hi,owner) and r[6:]==(node,"break")
                    for r in drawing.hir["jump"]):
                continue
            for index,kind in enumerate(("if","else")):
                arms = [row for (b,_),row in drawing.legs.items() if b==owner and
                        row[4:8]==(a,z,lo,hi) and row[-1]==kind]
                if len(arms)==1:
                    self.scopes[f"{node}.{index}"]=arms[0]

    def origins(self, point):
        key = tuple(point)
        if key not in self.cache:
            origins = set()
            work = [key]
            seen = set()
            while work:
                block, cut = work.pop()
                if (block, cut) in seen:
                    continue
                seen.add((block, cut))
                # A nearer value of _0 supersedes all earlier writes.
                last = max((j for j in self.stops.get(block, ()) if j < cut), default=None)
                if last is not None:
                    origins.add(self.sources[block, last])
                elif block == 0:
                    origins.add(None)
                else:
                    work.extend((bb, self.raw["blocks"][bb]["end"][1]+1)
                                for bb in self.prev.get(block, ()))
            self.cache[key] = frozenset(origins)
        return self.cache[key]

    def end_rows(self, op):
        site = self.raw["sites"][loc(op["at"])]
        # The frontend can remap a desugaring's callsite to the
        # whole written construct. Keep the narrower span as well.
        a, z = site["callsite"]
        rows = {site["line"], bisect_right(self.d.offs, z-1)}
        x, y = site["span"]
        if a <= x < y <= z:
            rows.add(bisect_right(self.d.offs, x))
        for exit in self.origins(op["at"]):
            if exit:
                rows.add(exit.line)
        # A temporary in a let-else scrutinee is gone before any
        # else-block statement. The actual failing edge is checked
        # separately. This only enumerates possible attachment rows.
        src = self.raw["vars"][op["place"]["local"]]["source"]
        u, v = src["callsite"]
        for left, right, opening, _, _, _, start, stop, *_ in self.failures.values():
            if start <= u < v <= left and right <= a < z <= stop:
                rows.add(opening)
        return rows

    def breaking(self, op):
        """Another possible row for a temporary column's exit mark.

        Require the write of () at a *written* break in the same loop.
        Follow only a linear chain of normal edges after the write.
        This identifies a column. It can't certify any particular drop.
        """
        if not self.breaks:
            return set()
        span = self.raw["vars"][op["place"]["local"]]["source"]["callsite"]
        end = self.raw["sites"][loc(op["at"])]["callsite"]
        block, cut = op["at"]
        seen = set()
        while block not in seen:
            seen.add(block)
            for pos,jump in self.breaks[block]:
                if pos<cut and any(loop[4:6]==(self.body,jump[6]) and
                        loop[0]<=span[0]<span[1]<=jump[0]<jump[1]<=end[1]<=loop[1]
                        for loop in self.d.hir["cycle"]):
                    return {jump[2]}
            if len(self.prev[block])!=1:
                break
            parent, = self.prev[block]
            data = self.raw["blocks"][parent]
            if [x for x in data["targets"] if not self.raw["blocks"][x[0]]["cleanup"]]!=[[block,0]]:
                break
            block,cut = data["end"]
        return set()

    def lane(self, m, anchor):
        """Check each segment of the visible lane against scoped HIR."""
        if not m.lane:
            return True
        for label in m.lane.split("/"):
            if label in self.scopes:
                leg = self.scopes[label]
                a, z, lo, hi = leg[:4]
                # A binding in a pattern can have its first mark
                # before the first statement in the arm itself.
                if not (lo <= m.line <= hi or leg[10] <= m.line <= leg[11]):
                    return False
                if anchor and not (a <= anchor[0] < anchor[1] <= z):
                    return False
            elif label in self.failures:
                a, z, lo, hi = self.failures[label][:4]
                if not lo <= m.line <= hi or anchor and not (a <= anchor[0] < anchor[1] <= z):
                    return False
            elif label in self.lowered:
                leg = self.lowered[label]
                if not leg[9] <= m.line <= leg[10]:
                    return False
                if anchor and not (leg[7] <= anchor[0] < anchor[1] <= leg[8]):
                    return False
            else:
                return False
        return True


def routes(d, raw):
    if not hasattr(d, "departures"):
        d.departures = {}
    body = raw["body"]
    if body not in d.departures or d.departures[body].raw is not raw:
        d.departures[body] = Routes(d, raw)
    return d.departures[body]
