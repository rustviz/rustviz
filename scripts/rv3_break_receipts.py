"""Read a joined break receipt from the source, HIR, raw uses and real edges.

No prepared caption, proof metadata or reachability result from the
producer enters the reconstruction. Both static predecessors count,
including mutually inconsistent tests of a common argument.
"""
from rv3_inventory import loc
from rv3_loop_visits import Visits


def unique(items):
    rows = list(items)
    return rows[0] if len(rows) == 1 else None


def within(span, outer):
    return outer[0] <= span[0] and span[1] <= outer[1]


def heading(d, arm):
    # Use the enclosing condition's HIR operand ranges. The compiler
    # tracks each input as a local, including in a comparison.
    a, b = arm[11:13]
    text = d.source[a:b].decode()
    operands = [u for u in d.hir["use"] if u[4] == arm[4] and within(u, (a, b))]
    if len(operands) == 1:
        name = operands[0][-1]
        if text in (name, "!" + name):
            return "When " + name + (" is true, " if text == name else " is false, ")
    if len(operands) == 2 and any(op[:2] == (a, b) and op[-1] == "binary"
                                  for op in d.hir["operation"]):
        x, y = sorted(operands)
        operator = d.source[x[1]:y[0]].decode().strip()
        if x[0] == a and y[1] == b and operator in ("&&", "||", "==", "!="):
            return ("When " + x[-1] + " " + operator + " " + y[-1]
                    + (" is true, " if operator in ("&&", "||") else ", "))


def branch(d, initializer, jump, binding):
    legs = [a for a in d.hir["leg"] if a[4] == initializer[4]]
    outer = unique(a for a in legs if within(a, initializer) and within(jump, a) and a[-1] == "if")
    arms = sorted((a for a in legs if within(a, jump) and a[-1] in ("if", "else")), key=lambda a: a[6])
    if not outer or len(arms) != 2 or arms[0][5] != arms[1][5]:
        return
    head = heading(d, outer)
    if not head:
        return
    raw = d.bodies[binding.body]
    cfg = Visits(raw)
    def span(event):
        return raw["sites"][loc(event["at"])]["span"]
    def events(kind):
        return [e for e in raw["events"] if e["k"] == kind and e["at"][0] in cfg.edges
                and (not e["at"][0] or e["at"][0] in cfg.later(0))
                and not e["place"]["projection"] and not e.get("imaginary")]
    assignments = events("Assignment")
    moves = events("Move")
    written = []
    sites = []
    names = []
    for arm in arms:
        move = unique(e for e in moves if e["op"] == "Use" and within(span(e), arm))
        if move is None:
            return
        local = move["place"]["local"]
        assignment = unique(e for e in assignments if e["at"] == move["at"] and e["op"] == "Use")
        use = unique(u for u in d.hir["use"] if u[4] == arm[4] and tuple(span(move)) == u[:2])
        if assignment is None or not use or not raw["vars"][local]["arg"]:
            return
        if not any((b.body, b.local, b.start, b.stop) == (binding.body, local, *use[5:7])
                   for b in d.bindings.get(use[-1], ())):
            return
        names.append(use[-1])
        sites.append(move["at"])
        written.append(assignment["place"]["local"])
    if written[0] != written[1] or names[0] == names[1]:
        return
    slot = written[0]
    i, j = [p[0] for p in sites]
    if i == j or i in cfg.later(j) or j in cfg.later(i):
        return
    if sorted(e["at"] for e in assignments if e["place"]["local"] == slot) != sorted(sites):
        return
    name = binding.name
    stores = sites
    if slot == binding.local:
        subject = f"The value for {name}"
    else:
        store = unique(e for e in assignments if e["place"]["local"] == binding.local and within(span(e), jump))
        if not store:
            return
        tag = store.get("aggregate") or {}
        consume = unique(e for e in moves if e["at"] == store["at"] and e["place"]["local"] == slot)
        if (not consume or tag.get("adt") != "Option" or tag["name"] != "Some"
                or tag["arity"] != 1 or store["at"][0] not in cfg.later(i) & cfg.later(j)):
            return
        subject = (f"The String in {name}" if raw["vars"][slot]["ty"] == "std::string::String"
                   else f"The Some payload of {name}")
        stores = [store["at"]]
    tail = f"{subject} comes from moving {names[0]} or {names[1]}."
    rereads = {}
    for e in events("Copy"):
        if e["op"] != "Use" or not within(span(e), arms[0][11:13]):
            continue
        src = e["place"]["local"]
        if not raw["vars"][src]["arg"] or raw["vars"][src]["ty"] != "bool":
            continue
        early = unique(a for a in events("Copy") if a["place"] == e["place"] and a["op"] == "Use"
                       and within(span(a), outer[11:13]) and e["at"][0] in cfg.later(a["at"][0]))
        if not early:
            continue
        def bypass(start, end, avoid):
            seen = {avoid}
            pending = [start]
            while pending:
                a = pending.pop()
                if a not in seen:
                    if a == end:
                        return True
                    seen.add(a)
                    pending.extend(cfg.edges[a])
            return False
        # A short-circuit operand can itself be skipped, even when it
        # dominates the second copy. The unqualified first read needs
        # every normal path from entry to go through it.
        forced = {early["at"][0]}
        while True:
            more = {a for a, targets in cfg.edges.items() if targets and targets <= forced} - forced
            if not more:
                break
            forced.update(more)
        if (0 in forced and not bypass(0, e["at"][0], early["at"][0])
                and not bypass(0, i, e["at"][0]) and not bypass(0, j, e["at"][0])):
            rereads[src] = (loc(early["at"]), loc(e["at"]))
    return head, tail, names, list(map(loc, sites)), list(map(loc, stores)), rereads


def inspect(d):
    d.break_claims = {}
    if not d.hir["jump"]:
        return
    for init in d.hir["initializer"]:
        if init[2] == init[3]:
            continue
        jumps = [j for j in d.hir["jump"] if j[-1] == "break" and j[4] == init[4] and within(j, init)]
        if not jumps:
            continue
        dest = unique(b for group in d.bindings.values() for b in group if (b.start, b.stop) == init[10:12])
        if not dest or dest.body not in d.bodies:
            continue
        for jump in jumps:
            check = branch(d, init, jump, dest)
            if not check:
                continue
            head, tail, names, reads, writes, again = check
            for m in d.marks:
                if (m.role != "dot" or not m.binding or m.binding.body != dest.body
                        or not jump[2] <= d.physical.get(m.line, m.line) <= jump[3]):
                    continue
                if m.binding == dest and m.column == dest.name:
                    if not all(s.startswith(head + dest.name + " ") and s.count("once the let ends on ") == 1
                               and s.endswith(". " + tail) for s in m.words):
                        d.flag(m, "break receipt", [head, tail, reads, writes])
                    else:
                        d.stats["break choice"] += 1
                        d.break_claims[id(m), tail] = "alternative moves"
                if m.binding.name in names:
                    leg = "if" if m.binding.name == names[0] else "else"
                    if any("move" in s and "join" in s and s.count(f"In the inner {leg} branch, ") < 2
                           for s in m.words):
                        d.flag(m, "break input arm", [leg, reads])
                if m.binding.local in again:
                    name = m.binding.name
                    given = [f"This copies the value in {name}.", f"Copy from {name}."]
                    expected = [head + f"this copies the value in {name} again.",
                                head + f"copy from {name} again."]
                    # Check the claimed pair. A mark containing only
                    # one operation doesn't assert a second read.
                    if not any("again." in w or w.lower().count(phrase) > 1
                               for w, phrase in zip(m.words, ("copies the value in ", "copy from "))):
                        continue
                    if not all(g in w and t in w for w, g, t in zip(m.words, given, expected)):
                        d.flag(m, "second test", [expected, again[m.binding.local]])
                    else:
                        d.stats["break second read"] += 1
                        for t in expected:
                            d.break_claims[id(m), t] = "conditional copy"
