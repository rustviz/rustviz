"""Distinguish a for-loop's normal back edge from its first entry.

Read the borrow and its reborrows through to a named holder. The last
stores on a real predecessor determine which line can explain a
restriction there. The calls on either side of the loop are checked
separately against the indexed region exits. No tooltip evidence is
used to select a loan or a path.
"""
from collections import Counter, defaultdict

from rv3_borrows import edge_matches, issue_store, issued
from rv3_boundaries import edges
from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets


def origin(b, write):
    """Follow a direct Ref or an exclusive chain of temporaries."""
    n = write
    seen = set()
    while n not in seen:
        seen.add(n)
        out = b.events[n]
        if out["k"] != "Assignment" or out["place"]["projection"]:
            return
        if out["op"] == "Ref":
            i = issued(b, n)
            if i is None:
                return
            q = b.events[i]
            if q["kind"] != "Mut { kind: Default }" or q["loan"] is None:
                return
            source = q["place"]
            if b.root(source["local"]):
                site = b.site(i)
                a, z = site["span"]
                start, stop = b.site(write)["span"]
                addresses = [r for r in b.d.hir["address"]
                             if r[:2] == (a, z) and r[4] == b.owner]
                if (not site["macros"] and not site["lowering"] and start <= a < z <= stop
                        and len(addresses) == 1 and addresses[0][2:4] == (site["line"], site["line"])
                        and source["projection"] in ([], ["deref"])):
                    return i
                return
            if source["projection"] != ["deref"]:
                return
        elif out["op"] == "Use":
            i = only(b.peers(out["at"], {"Move", "Copy"}))
            if i is None:
                return
            move = b.events[i]
            source = move["place"]
            if move["k"] != "Move" or move["copy_type"] or move["ordinal"] != 0 or source["projection"]:
                return
        else:
            return
        slot = source["local"]
        n = only(b.defs[slot])
        if n is None or not b.scratch(slot) or b.users[slot] != [i] or not b.reaches(n, i):
            return


def last_writes(b, slot, at, head=None):
    """Stop at the first assignment on each incoming normal history."""
    writes = {tuple(b.events[n]["at"]): n for n in b.defs[slot]}
    stack = [tuple(at)]
    seen = set()
    found = set()
    while stack:
        p = stack.pop()
        if p in seen:
            continue
        seen.add(p)
        if p == head or p == (0, 0):
            return set()
        if p in writes:
            found.add(writes[p])
            continue
        k, j = p
        prior = [(k, j - 1)] if j else [q for q in b.pred[p] if p in edges(b, list(q))]
        if not prior:
            return set()
        stack.extend(prior)
    return found


def back_edge(b, cycle):
    start, stop, lo, hi, owner, *_ = cycle
    if owner != b.owner:
        return
    span = [start, stop]
    def generated(at):
        site = b.sites[loc(at)]
        return site["callsite"] == span and "Desugaring(ForLoop)" in site["lowering"]
    head = only(tuple(v["end"]) for v in b.blocks if v["real"] and not v["cleanup"]
                and generated(v["end"]) and v["end"][1] == 0 and len(edges(b, v["end"])) == 1
                and b.blocks[edges(b, v["end"])[0][0]].get("lang") == "IteratorNext")
    if head is None:
        return
    # The initial IntoIterator and a written continue reach this same
    # header, but neither assigns the loop body's implicit unit here.
    return only((p, head) for p in b.pred[head]
                if generated(p) and edges(b, list(p)) == [head]
                and any(b.events[i]["unit"] and b.events[i]["constant"] and generated(b.events[i]["at"])
                        for i in b.kind["Assignment"]
                        if b.events[i]["at"][0] == p[0] and b.events[i]["at"][1] < p[1]))


def uses_holder(b, slot, call):
    """The receiver of this exact call must use *slot."""
    q = b.events[call]
    block = b.blocks[q["at"][0]]
    span = tuple(b.site(call)["span"])
    apps = [a for a in b.d.hir["application"] if a[:2] == span and a[4] == b.owner
            and a[-1] == "method" and a[-2] == q["arity"]]
    if (q["at"] != block["end"] or not q["callee"] or q["callee"] != block.get("callee")
            or len(apps) != 1 or q["successor"] not in block["checked_targets"]):
        return False
    i = only(n for n in b.peers(q["at"], "Move") if b.events[n]["ordinal"] == 1)
    if i is None:
        return False
    arg = b.events[i]
    r = only(n for n in b.kind["Reservation"] if b.events[n]["store"] == arg["place"]
             and b.events[n]["place"] == dict(local=slot, projection=["deref"]))
    if r is None or arg["op"] != "Call" or arg["copy_type"]:
        return False
    w = issue_store(b, r)
    if w is None or not b.reaches(w, i):
        return False
    loan = b.events[r]["loan"]
    return (loan is not None and b.raw["loans"][loan].get("activate") == q["at"]
            and q["successor"] and tuple(q["successor"]) in edges(b, q["at"]))


def no_more_uses(b, local, after):
    """No direct use of this unassigned parameter remains after return."""
    uses = {tuple(b.events[i]["at"]) for i in b.users[local]
            if b.events[i]["k"] != "ScopeEnd"}
    stack = [tuple(after)]
    seen = set()
    while stack:
        p = stack.pop()
        if p in seen:
            continue
        seen.add(p)
        if p in uses:
            return False
        stack.extend(edges(b, list(p)))
    return True


def require(b, local, where, words, anchor):
    role, row, end = where
    views = [t.m for t in b.participants[local] if t.m.role == role and not t.m.lane
             and (t.m.line, t.m.end) == (row, end) and t.m.column == b.root(local)
             and t.m.binding == b.binding(t.m, t.m.handle) and t.m.endpoints == (t.m.handle, None)]
    expected = list(words)
    for mode in (0, 1):
        b.d.stats["reassigned reference"] += 1
        if len(views) != 1 or views[0].words[mode] != expected[mode]:
            b.d.flag(views[0] if views else anchor, "reassigned reference",
                     (b.body, local, where, expected[mode], len(views)), mode)


def restrictions(b, slot, issues, cycle, edge):
    latch, head = edge
    lo, hi = cycle[2:4]
    last = last_writes(b, slot, latch, head)
    if not last or not last <= issues.keys():
        return
    groups = defaultdict(set)
    for n, i in issues.items():
        p = b.events[i]["place"]
        groups[p["local"], bool(p["projection"])].add(n)
    for (local, indirect), source in groups.items():
        if len(source) < 2:
            continue
        root = b.root(local)
        place = ("*" if indirect else "") + root
        anchor = next((m for m in b.d.marks if m.binding and
                       (m.binding.body, m.binding.local) == (b.body, local)), b.d.marks[0])
        action = f"use {place} through {root}" if indirect else f"use {place} as a whole"
        merged = (f"While the mutable borrow of {place} lasts, you can’t {action}.",
                  f"During {place}’s mutable borrow, you can’t {action}.")
        arrivals = source & last
        row = max(b.site(w)["line"] for w in last)
        for a, z, _, tail in b.d.hir["if"]:
            if (cycle[0] < a <= z < cycle[1] and any(
                    a <= b.site(w)["span"][0] < b.site(w)["span"][1] <= z for w in last)):
                row = max(row, tail)
        if not lo < row < hi:
            continue
        if len(arrivals) > 1:
            require(b, local, ("line", row, hi), merged, anchor)
        if len(arrivals) == 1:
            n, = arrivals
            line = b.site(issues[n])["line"]
            if not lo < line <= row:
                continue
            if indirect:
                pair = (f"While L{line}’s mutable reborrow through {root} lasts, you can’t access {place} through {root}.",
                        f"During L{line}’s reborrow, you can’t access {place} through {root}.")
            elif len(last) == 1 and not any(
                    b.site(j)["span"][0] >= cycle[1] and b.events[j]["k"] != "ScopeEnd"
                    for j in b.users[slot]):
                pair = (f"{place} is mutably borrowed. You can’t use it directly here.",
                        f"No direct access to {place}.")
            elif len(last) > 1:
                pair = (f"L{line}’s mutable borrow of {place} can reach here. While it lasts, you can’t use it directly.",
                        f"L{line}’s mutable borrow of {place} may still count. During it, you can’t use it directly.")
            else:
                pair = (f"Rust accounts for L{line}’s mutable borrow of {place}. While it lasts, you can’t use it directly.",
                        f"During L{line}’s mutable borrow of {place}, you can’t use it directly.")
            require(b, local, ("line", row, hi), pair, anchor)

        for call in b.kind["CallResult"]:
            q = b.events[call]
            row = b.site(call)["line"]
            before = lo < row < hi
            if (not before and row <= hi) or not uses_holder(b, slot, call):
                continue
            origins = source & last_writes(b, slot, q["at"])
            if len(origins) < 2 or not origins <= issues.keys():
                continue
            ends = list(b.peers(q["at"], "LoanEnd"))
            if not all(any(b.events[j]["successor"] == q["successor"] and edge_matches(b, issues[w], j)
                           for j in ends) for w in origins):
                continue
            # Only the immediate call on this visit. More distant
            # guarded uses can have several distinct exit cues.
            start = lo if before else hi
            if b.site(call)["macros"] or row <= start:
                continue
            a, z = b.site(call)["span"]
            if (before != (cycle[0] < a < z < cycle[1]) or any(
                    start < u <= v < row and y <= a for x, y, u, v in b.d.hir["stmt"])):
                continue
            # A nested decision needs its own path proof.
            if any(x[0] <= a < z <= x[1] and x[0:2] != cycle[0:2] for x in b.d.hir["if"]):
                continue
            clauses = []
            for w in sorted(origins, key=lambda n: b.site(issues[n])["line"]):
                i = issues[w]
                direct = b.events[i]["store"] == b.events[w]["place"]
                recipient = f" created for {b.root(slot)}" if direct else ""
                clauses.append(f"L{b.site(i)['line']}’s possible mutable borrow of {place}{recipient}")
            cue = "On each pass, " if before else "After the loop, "
            full = " ".join(f"The checker stops tracking {v} here." for v in clauses)
            brief = " ".join(f"Tracking ends for {v}." for v in clauses)
            if (not before and indirect and b.v[local]["arg"] and not b.defs[local]
                    and no_more_uses(b, local, q["successor"])):
                full += f" This function needs no more direct uses of the reference originally passed as {root}."
                brief += f" No more direct uses of the incoming reference in {root}."
            require(b, local, ("dot", row, row),
                    (cue + full[0].lower() + full[1:], cue + brief[0].lower() + brief[1:]), anchor)
            if before and all(lo < b.site(issues[w])["line"] < hi for w in origins):
                action = f"use {place} through {root}" if indirect else f"use {place} directly"
                pair = (f"A mutable borrow of {place} from the previous iteration can reach here. "
                        f"While it lasts, you can’t {action}.",
                        f"During a mutable borrow of {place} from the previous iteration, you can’t {action}.")
            else:
                pair = merged
            require(b, local, ("line", start, row), pair, anchor)


def inspect(d):
    if not d.hir["cycle"]:
        return
    targets = None
    for raw in d.bodies.values():
        if (not any(q.get("lang") == "IteratorNext" for q in raw["blocks"])
                or not any(q["ref"] and not q["immutable_ref"] and q.get("names")
                           for q in raw["vars"])):
            continue
        definitions = Counter(e["place"]["local"] for e in raw["events"]
                              if e["k"] == "Assignment" and not e["place"]["projection"])
        if not any(n > 1 and raw["vars"][l]["ref"] and raw["vars"][l].get("names")
                   for l, n in definitions.items()):
            continue
        if targets is None:
            targets = list(pointer_targets(d))
        b = Body(d, raw, targets)
        for slot, writes in list(b.defs.items()):
            if len(writes) < 2 or not b.v[slot]["ref"] or b.v[slot]["immutable_ref"] or not b.root(slot):
                continue
            issues = {n: origin(b, n) for n in writes}
            if None in issues.values():
                continue
            for cycle in d.hir["cycle"]:
                edge = back_edge(b, cycle)
                if edge:
                    restrictions(b, slot, issues, cycle, edge)
