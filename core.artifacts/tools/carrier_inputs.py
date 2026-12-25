"""Extend the literal operand test to inputs of calls and projected stores.

A route is a necessary condition. The type of an opaque result need not
depend on every argument. Keep this check separate from the more literal
one and from the compiler trials for lifetime dependence.
"""
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from carrier_paths import Replay, canonical, path, prefix


def address(place, pointers):
    found = place[:1]
    for part in place[1:]:
        if part == '"deref"' and found in pointers:
            found = pointers[found]
        else:
            found += (part,)
    return found


def component(store, source):
    agg = store.get("aggregate")
    if not agg:
        return ()
    n = source["ordinal"]
    assert n is not None
    if agg["kind"] == "enum":
        return canonical({"downcast": agg["variant"]}), canonical({"field": n})
    return (canonical({"field": n}),)


def overlap(x, y):
    return prefix(x, y) or prefix(y, x)


class Inputs(Replay):
    """Track the address of each pointer only until another store.

    The underlying graph walk keeps paths separate. Two states with
    identical dependencies but different pointer bindings are distinct
    until the point where the pointers cease to matter.
    """
    def update(self, at, fields):
        aliases = {s:t for marker, s, t in (k for k in fields if k[0] == "@")}
        prior = {k for k in fields if k[0] != "@"}
        events = self.events[at]
        assignments = [e for e in events if e["k"] in ("Assignment", "CallResult")]
        reads = [e for e in events if e["k"] in ("Move", "Copy", "Borrow", "Reservation")]
        removed = [address(path(e["place"]), aliases) for e in events
                   if e["k"] in ("ScopeEnd", "Move", "Assignment", "CallResult")]
        pending = {s:t for s,t in aliases.items() if not any(prefix(k,s) for k in removed)}
        result = {r for r in prior if not any(prefix(k,r) for k in removed)}
        for store in assignments:
            dst = address(path(store["place"]), aliases)
            call = store["k"] == "CallResult"
            supplied, outputs = [], []
            for e in reads:
                raw = path(e["place"])
                src = address(raw, aliases)
                if e["k"] in ("Borrow", "Reservation"):
                    if dst != src:
                        pending[dst] = src
                    if raw in self.loans or src in self.loans:
                        result.add(dst)
                        if at not in self.origins:
                            self.origins.append(at)
                    if any(overlap(r, src) or overlap(r, raw) for r in prior):
                        result.add(dst)
                    continue
                if call:
                    if any(overlap(r, src) for r in prior):
                        supplied.append(src)
                    # A function can also constrain the lifetime of a
                    # value behind an &mut argument, not just the result.
                    if src in aliases and re.match(r"^&(?:'\S+ )?mut ", e.get("type") or ""):
                        outputs.append((src, aliases[src]))
                    continue
                target = dst + component(store,e)
                for key in prior:
                    if prefix(src, key):
                        result.add(target + key[len(src):])
                    elif prefix(key, src):
                        result.add(target)
                for key, pointee in aliases.items():
                    if prefix(src, key):
                        new = target + key[len(src):]
                        if new != pointee:
                            pending[new] = pointee
            if call and supplied:
                result.add(dst)
                for arg, place in outputs:
                    if any(src != arg for src in supplied):
                        result.add(place)
        assert all(len(p) < 48 for p in result)
        result.update(("@", k, v) for k, v in pending.items())
        return frozenset(result)
