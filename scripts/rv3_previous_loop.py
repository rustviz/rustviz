"""Identify exhaustion on a later iterator's input.

Match the new loop by its IntoIterator call and its HIR extent. The
earlier loop needs a distinct HIR span and a forced None successor
of the switch on its own Iterator::next result.
"""
import re

from rv3_contact import column, on_site
from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets
from rv3_passes import forced
from rv3_paths import backward, cycle, loop_result, outcomes


def previous(b, n, start):
    goal = b.events[n]["at"][0]
    loops = [q for q in b.d.hir["cycle"] if q[4] == b.owner]
    for case in outcomes(b, goal):
        if case[:2] != ("variant", "None"):
            continue
        call = loop_result(b, case)
        k, to, j = case[2:5]
        if (call is None or backward(b, goal, k) != to or not forced(b, to, goal)
                or not cycle(b, k)):
            continue
        sites = b.site(call), b.site(j), b.sites[loc(b.blocks[k]["end"])]
        header = only(q for q in loops if q[1] <= start and all(
            "Desugaring(ForLoop)" in s["lowering"] and tuple(s["callsite"]) == q[:2] for s in sites))
        if not header or sum(q[2] == header[2] for q in loops) != 1:
            continue
        line = only(i for i, actual in b.d.physical.items() if actual == header[2])
        if line:
            yield line, call, k, to


def setup(b, m):
    for n in b.kind["CallResult"]:
        e = b.events[n]
        g = b.blocks[e["at"][0]]
        s = b.site(n)
        if (g.get("lang") != "IntoIterator" or e["at"] != g["end"]
                or b.rows[n]["lane"] != "normal" or not on_site(b, n, m)
                or e["successor"] not in g["targets"] or "Desugaring(ForLoop)" not in s["lowering"]):
            continue
        current = only(q for q in b.d.hir["cycle"] if q[4] == b.owner
                       and q[:2] == tuple(s["callsite"]))
        if current:
            yield n, e, s, current


def earlier_label(b, event, m):
    """A single preceding exhaustion, including the first in a sequence.

    Require the cited occurrence to be inside the new iterator input,
    as well as the exact same forced None edge on both operations.
    """
    here = b.site(event)
    for n, _, site, current in setup(b, m):
        a, z = here["span"]
        lo, hi = site["span"]
        if not (lo <= a < z <= hi and on_site(b, event, m)):
            continue
        before = only(previous(b, event, current[0]))
        if before and before == only(previous(b, n, current[0])):
            yield before[0]


def inputs(b, m):
    if m.role not in ("dot", "call", "arrow") or m.line != m.end:
        return
    for n, e, s, current in setup(b, m):
        if m.role == "arrow":
            key = b.binding(m, m.endpoints[0])
        else:
            key = m.binding or b.binding(m, m.handle)
        if not key or key.body != b.body or not b.d.on_branch(m):
            continue
        if m.role == "dot" and key == b.d.temp_bindings.get(m.handle):
            if (key.start, key.stop) != current[:2]:
                continue
            # The lowered loop stores the result in its iterator slot.
            copies = [x for x in b.users[e["place"]["local"]]
                      if b.events[x]["k"] == "Move" and b.definition(x) == n]
            use = only(copies)
            if use is None or not any(b.events[j]["place"] == {"local":key.local, "projection":[]}
                                      for j in b.peers(b.events[use]["at"], "Assignment")):
                continue
            origins = [n]
        else:
            if not column(b, key.local, m, 0 if m.role == "arrow" else None):
                continue
            origins = []
            lo, hi = s["span"]
            for i in b.users[key.local]:
                x = b.events[i]
                a, z = b.site(i)["span"]
                if (x["k"] in {"Move", "Borrow", "Copy"} and lo <= a < z <= hi
                        and b.rows[i]["lane"] == "normal" and on_site(b, i, m)
                        and any(a <= u[0] < u[1] <= z and u[4:7] == (b.owner, key.start, key.stop)
                                for u in b.d.hir["use"])):
                    origins.append(i)
        for i in origins:
            before = only(previous(b, i, current[0]))
            if before and before == only(previous(b, n, current[0])):
                yield before, b.body, i, n


def inspect(d):
    marks = [m for m in d.marks if m.hit and any(re.search(
        r"When the loop(?: on L\d+)? runs out of items, ", s) for s in m.words)]
    if not marks or len(d.hir["cycle"]) < 2:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        if not any(g.get("lang") == "IntoIterator" for g in raw["blocks"]):
            continue
        b = Body(d, raw, targets)
        for m in marks:
            evidence = only(inputs(b, m))
            if not evidence:
                continue
            prefix = f"When the loop on L{evidence[0][0]} runs out of items, "
            for s, words in enumerate(m.words):
                if not words.startswith(prefix):
                    d.flag(m, "previous iterator not identified", evidence, s)
                else:
                    d.stats["previous iterator identified"] += 1
