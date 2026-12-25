"""Check the visit graph used for event evidence against the compiler graph.

Use (MIR instruction, incoming exit) as a location. Reconstruct visits
by following all in-scope predecessors and successors from every marked
location. An exit from a group is the first transition out of the same
written evaluation. Check every incoming edge, including the edges on
either side of a virtual loan end. Also require the pins of the physical
layout to occur exactly once in the pass before loop copies.
"""

from collections import defaultdict, Counter
from bisect import bisect_right


def inside(big, small):
    return small != [0, 0] and big[0] <= small[0] and small[1] <= big[1]


def outer_macros(w, raw, succ, back):
    """Recover each enclosing invocation and the points a hidden test covers.

    Follow the two successors of the branch in the compiler dump. Stop
    when execution leaves its source span. Another argument of the same
    call can come after a nested test without being conditional on it.
    """
    choices = w["forks"]["choices"]
    spans = {}
    for block, choice in choices.items():
        span = choice["source"]
        if choice["kind"] == "Macro":
            spans[int(block)] = span
        elif choice["kind"] == "Guard":
            # A match supplied by a library macro tests the pattern
            # before reaching a guard supplied by the caller.
            bb, step = raw["blocks"][int(block)]["end"]
            site = raw["sites"].get(f"bb{bb}[{step}]")
            if site and site["macros"] and site["callsite"] != span and inside(site["callsite"], span):
                spans[int(block)] = site["callsite"]
    calls, gated = {}, set()
    if not spans:
        return calls, gated
    boxes = sorted(spans.values(), key=lambda t: t[0]-t[1])
    prev = defaultdict(list)
    for e, (a, b) in enumerate(w["edges"]):
        prev[b].append((e,a))
    for i, (pos, stmt, kind, jump, original) in enumerate(w["places"]):
        left = i
        # Contract a compiler-only chain between two operands before
        # looking up the surrounding invocation.
        while pos[0] == pos[1] and kind == "Silent" and len(prev[left]) == 1:
            edge, left = prev[left][0]
            p, s, k, _, _ = w["places"][left]
            if s != stmt or edge in back:
                break
            pos, kind = p, k
        if pos[0] != pos[1]:
            for box in boxes:
                if inside(box, pos):
                    calls[i] = box
                    break
    for i, (bb, index) in enumerate(w["locations"]):
        if bb not in spans or len(succ[i]) < 2:
            continue
        box = spans[bb]
        todo = [i]
        seen = set()
        while todo:
            n = todo.pop()
            if n in seen or n not in calls:
                continue
            seen.add(n)
            start, end = w["places"][n][0]
            if start != end and not inside(box, [start, end]):
                continue
            gated.add(n)
            todo.extend(w["edges"][e][1] for e in succ[n] if e not in back)
    return calls, gated


def entries(nodes, selected):
    """Discard repeated sightings reachable from an earlier choice."""
    if len(selected) == 1:
        return selected
    first = set()
    for n in selected:
        todo = [n]
        seen = set()
        while todo:
            here = todo.pop()
            if here != n and here in selected:
                break
            if here in seen:
                continue
            seen.add(here)
            todo.extend(a for a, _, _ in nodes[here][2] if a is not None)
        else:
            first.add(n)
    return first


def lane(w, point, audit, arms=None):
    local, stmt, kind, jump, raw = w["places"][point]
    if arms is None:
        arms = w["decisions"][point][1]
    for i in reversed(arms):
        tested, body, pattern = w["tests"][i]
        if w["arms"][i]["lane"] is None:
            if body[0] == body[1]:
                continue
            call = audit.expansions.get(point)
            if call and point not in audit.hidden and inside(call, tested):
                return i
            return None
        if inside(local, tested) or (
            inside(w["ranges"][stmt], tested) if stmt is not None else inside(tested, local)
        ):
            return i


def introduced(w, r, jump, audit):
    if jump is not None:
        return lane(w, jump, audit)
    return lane(w, r["at"], audit, r["arms"])


def region(w, n, expansions):
    pos, s, kind, exit, verbatim = w["places"][n]
    if exit is not None:
        return {"Jump": n}
    if kind == "ScopeEnd" and s is None:
        return {"Closing": pos[1]}
    if s is None:
        return {"Outside": pos}
    if n in expansions:
        return {"Expansion": expansions[n]}
    arm = None
    for id in w["decisions"][n][1]:
        if w["arms"][id]["lane"]:
            continue
        _, _, pattern = w["tests"][id]
        phase = "Body"
        if pattern:
            if inside(pattern[0], pos):
                phase = "Binding"
            elif pattern[1] and inside(pattern[1], pos):
                phase = "Guard"
        arm = [id, phase]
    return {"Operation": [s, arm, pos]}


class Audit:
    def __init__(self, w, note, raw):
        self.stopped = {tuple(b["end"]) for b in raw["blocks"] if b["diverges"]}
        self.back = set(w["occurrences"]["backs"])
        self.paths = defaultdict(list)
        for i, (a, b) in enumerate(w["edges"]):
            self.paths[a].append(i)
        self.expansions, self.hidden = outer_macros(w, raw, self.paths, self.back)
        self.continues = {}
        self.whole = {}
        self.nested = [set() for _ in w["locations"]]
        for i, (_, close, _, points, _) in enumerate(w["operations"]):
            if close != None:
                for p in points:
                    self.nested[p].add(i)
        for p, (_, op, *_) in enumerate(w["places"]):
            if op == None or len(self.paths[p]) < 2:
                continue
            close = w["operations"][op][1]
            if close == None:
                continue
            ways = self.common(w, p, op, close)
            if ways:
                self.whole[p] = (op, ways)
        # Find the surviving alternative by walking back from the
        # common exit. Reaching a different incoming way is insufficient.
        from next_limits import Gaps, key
        gaps = Gaps(w, raw)
        shared = set()
        for i, release in enumerate(w["releases"]):
            e = release["edge"]
            if e is None or w["edges"][e][0] not in self.whole:
                continue
            op, exits = self.whole[w["edges"][e][0]]
            column = gaps.slots[i][0]
            if column is None:
                continue
            point = w["edges"][next(iter(exits))][1]
            close = w["operations"][op][1]
            first = gaps.pred[point]
            ways = first.intersection(w["cuts"][close][3])
            if first == ways:
                at = key({"Before": point})
            elif len(ways) == 1 and not w["cuts"][close][4]:
                at = key({"Along": next(iter(ways))})
            else:
                at = key({"Entering": [close, point]})
            loans = set(gaps.loans.get((column, at), ()))
            if release["loan"] not in loans:
                continue
            labels = [label for (slot, pos, _), label in gaps.states.items()
                      if slot == column and pos == at]
            if not labels or not all(label and not label[1][0].get("may") for label in labels):
                continue
            stops = gaps.first(e)
            if stops and any(all(gaps.continues(e, stop, loan) for stop in stops)
                             for loan in loans - {release["loan"]}):
                shared.add(e)
        self.note = note
        self.w = w
        self.ins = defaultdict(list)
        self.out = defaultdict(list)
        detail = w["occurrences"]
        count = len(w["locations"])
        enter = count, None
        jumps = {n for n, (_, _, _, j, _) in enumerate(w["places"]) if j is not None}
        back = set(detail["backs"])
        meet = set(detail["meet"])
        tails = set(map(tuple, detail["tails"]))
        cuts = {int(e): n for e, n in detail["cuts"].items()}
        outputs = defaultdict(list)
        groups = {enter: "Entry"}
        edges = w["edges"] + [[count, 0]]
        for e, (a, b) in enumerate(edges):
            outputs[a].append((e, b))
        for n in range(count):
            suffix = region(w, n, self.expansions)
            if suffix != w["regions"][n]:
                note("error source region", [n, suffix, w["regions"][n]])
            groups[n, None] = suffix
        for n, j in tails:
            groups[n, j] = {"Jump": j}

        def add(a, b, e):
            self.out[a].append((b, e))
            if b is not None:
                self.ins[b].append((a, e))

        todo = [enter]
        seen = set()
        while todo:
            k = todo.pop()
            if k in seen:
                continue
            seen.add(k)
            a, j = k
            if j is None and a in jumps:
                j = a
            for e, b in outputs[a]:
                end = None
                if e not in back:
                    tail = (b, j) in tails or (
                        b in meet and all((q, j) in tails for _, q in outputs[b])
                    )
                    end = (b, j if tail else None)
                    if end not in groups and end[1] != None:
                        groups[end] = {"Jump": end[1]}
                    todo.append(end)
                if e in cuts:
                    mid = cuts[e], end and end[1]
                    if mid not in groups:
                        fresh = set(w["edge_arms"][e]) - set(w["decisions"][a][1])
                        selected = [
                            h
                            for h in w["edge_arms"][e]
                            if h in fresh
                            and w["arms"][h]["lane"] is None
                            and w["tests"][h][1][1] > w["tests"][h][1][0]
                        ]
                        groups[mid] = (
                            {"Enter": selected[-1]}
                            if selected and e not in shared
                            else groups[k]
                        )
                        add(mid, end, e)
                    add(k, mid, e)
                else:
                    add(k, end, e)
        self.reached = seen | {a for a in self.ins if a[0] > count}
        self.groups = groups
        self.active = detail["storage"]
        # Trace each instruction back to the unique start reached
        # without crossing a region or a re-entry. Work backwards
        # on demand, caching full sets of constituent instructions.
        roots = {}
        ancestors = defaultdict(set)
        for point in self.reached:
            todo = [point]
            while todo:
                k = todo[-1]
                if k in roots:
                    todo.pop()
                    continue
                incoming = [p for p, e in self.ins[k]]
                unseen = [p for p in incoming if p not in roots]
                if unseen:
                    todo.extend(unseen)
                    continue
                starts = {roots[p] if groups[p] == groups[k] else k for p in incoming}
                roots[k] = next(iter(starts)) if len(starts) == 1 else k
                ancestors[roots[k]].add(k)
                todo.pop()
        self.parts = {a: ancestors[r] for a, r in roots.items()}
        self.details = {}

    def common(self, w, p, op, close):
        # Try every possible way out of this choice and require
        # the first statement exit to be the very same gap.
        domain = set(w["operations"][op][3])
        stop = set(w["cuts"][close][3])
        todo = list(self.paths[p])
        seen = set()
        ends = set()
        while todo:
            e = todo.pop()
            if e in seen:
                continue
            seen.add(e)
            if e in self.back:
                return None
            if e in stop:
                ends.add(e)
                continue
            n = w["edges"][e][1]
            if n not in domain or not self.paths[n]:
                return None
            if any(
                len(w["operations"][j][3]) < len(domain)
                or (
                    len(w["operations"][j][3]) == len(domain) and w["places"][n][1] == j
                )
                for j in self.nested[n]
                if j != op
            ):
                return None
            todo.extend(self.paths[n])
        if len({w["edges"][e][1] for e in ends}) == 1:
            return ends

    def extend(self, op, gates):
        for p, (id, ends) in self.whole.items():
            if id == op:
                for ways in gates.values():
                    if ends <= ways:
                        ways.update(self.paths[p])

    def escapes(self, op, e):
        # A failure operand may evaluate several more expressions
        # before it diverges. Look for just one way out of the
        # enclosing statement. Loops also count as ways out.
        if op is None or e is None or e >= len(self.w["edges"]) or e in self.back:
            return True
        key = (op, e)
        if key not in self.continues:
            points = self.w["operations"][op][3]
            seen = set()
            pending = [e]
            while pending:
                edge = pending.pop()
                if edge in seen:
                    continue
                seen.add(edge)
                n = self.w["edges"][edge][1]
                if edge in self.back or n not in points:
                    break
                if tuple(self.w["locations"][n]) in self.stopped:
                    continue
                if not self.paths[n]:
                    break
                pending.extend(self.paths[n])
            else:
                self.continues[key] = False
                return False
            self.continues[key] = True
        return self.continues[key]

    def connected(self, start):
        return self.parts[start]

    def check(self, col, paths, groups):
        slot, pins, rows, roles = paths
        original = Counter(
            (pin, p, j) for _, nodes in rows for p, j, _, _, ids in nodes for pin in ids
        )
        current = Counter(
            (pin, p, j)
            for _, nodes in groups
            for p, j, _, _, ids in nodes
            for pin in ids
        )
        if current != original or any(v != 1 for v in current.values()):
            self.note(
                "error pins changed before layout",
                [
                    slot,
                    list((current - original).items())[:4],
                    list((original - current).items())[:4],
                ],
            )
        self.note("bindings checked before projection")
        active = self.active[col] if slot != None else None
        seen = set()
        for group, nodes in groups:
            keys = [(p, j) for p, j, *_ in nodes]
            target = set(keys)
            if not target <= self.reached:
                self.note(
                    "error unknown visit",
                    [slot, group, list(target - self.reached)[:3]],
                )
                continue
            if (
                not nodes
                or not any(ids for *_, ids in nodes)
                or len(target) != len(keys)
                or target & seen
            ):
                self.note("error repeated or empty operation", [slot, group])
                continue
            seen.update(target)
            whole = self.connected(keys[0])
            if whole != target:
                self.note(
                    "error incomplete operation",
                    [slot, group, list(whole - target)[:3], list(target - whole)[:3]],
                )
            if group in self.details and self.details[group] != whole:
                self.note("error changed membership across bindings", [slot, group])
            self.details[group] = whole
            self.note("visits checked against the compiler")
            for i, (p, j, ins, ex, ids) in enumerate(nodes):
                here = p, j
                incoming = Counter(
                    (
                        prev if prev in target else None,
                        e,
                        active is None or bool(bisect_right(active, e) % 2),
                    )
                    for prev, e in self.ins[here]
                )
                actual = Counter(
                    (keys[prev] if prev != None else None, e, live)
                    for prev, e, live in ins
                )
                if incoming != actual or any(
                    prev is not None and prev >= i for prev, _, _ in ins
                ):
                    self.note(
                        "error operation input",
                        [slot, here, list(incoming.items()), list(actual.items())],
                    )
                leaving = Counter(e for to, e in self.out[here] if to not in target)
                if not self.out[here]:
                    leaving[None] = 1
                if leaving != Counter(ex):
                    self.note("error operation exit", [slot, here, list(leaving), ex])
                if ins and len(ins) > 1:
                    self.note("operation with joined inputs")
        return groups


def statement(w, nodes):
    start = next(
        (
            j if j != None else p
            for p, j, *_ in nodes
            if (j if j != None else p) < len(w["places"])
            and w["places"][j if j != None else p][1] != None
        ),
        None,
    )
    if start is None:
        return None
    return w["places"][start][1]


def closing(w, nodes):
    op = statement(w, nodes)
    return w["operations"][op][1] if op is not None else None
