"""Check a shared end of a conditional binding against HIR and normal MIR."""
import re
from rv3_observe import Body, only
from rv3_paths import written_row
from rv3_inventory import loc


def conditional(b, m):
    key = m.binding
    if (not key or key.body != b.body or m.role != "dot" or m.lane
            or m.endpoints != (m.handle, None) or m.line != m.end
            or key.name != m.column or key not in b.d.declared.get(m.handle, ())
            or not b.d.on_branch(m)):
        return
    test = only(s for s in b.d.hir["test"] if s[4] == b.owner
                and s[6] <= key.start < key.stop <= s[7])
    if not test:
        return
    op = only(s for s in b.d.hir["operation"] if s[4] == b.owner and s[-1] == "binary"
              and s[10:12] == test[:2] and b.d.source[s[7]:s[10]].strip() == b"&&")
    if not op:
        return
    write = only(n for n in b.defs[key.local] if b.events[n]["k"] == "Assignment"
                 and not b.events[n]["place"]["projection"])
    if write is None:
        return
    a, z = b.site(write)["span"]
    if not test[6] <= a <= key.start < key.stop <= z <= test[7]:
        return
    ends = [n for n in b.users[key.local] if b.events[n]["k"] == "ScopeEnd"]
    if len(ends) < 2 or len({tuple(b.site(n)["span"]) for n in ends}) != 1:
        return
    for n in ends:
        site = b.site(n)
        x, y = site["span"]
        if (site.get("ends_slot") != key.local or b.d.source[x:y] != b"}"
                or site["span"] != site["callsite"] or m.line != written_row(b, n)):
            return
    # Replay the actual outgoing edges. Require evidence of a joined
    # continuation reached with and without an end. Every end must be
    # preceded by the binding. Reset neither history at a back edge.
    store = b.events[write]["at"][0]
    exits = {b.events[n]["at"][0] for n in ends}
    if store in exits:
        return
    for split, block in enumerate(b.blocks):
        if not block["real"] or block["cleanup"] or not block.get("switch"):
            continue
        u, v = b.sites[loc(block["end"])]["span"]
        if not op[6] <= u < v <= op[7]:
            continue
        branches = {t[0] for t in block["targets"]}
        if len(branches) != 2:
            continue
        paths = {x: set() for x in branches}
        for x in branches:
            work = [(x, "skipped")]
            while work:
                q, history = work.pop()
                if ((q, history) in paths[x] or q == split or b.blocks[q]["cleanup"]
                        or not b.blocks[q]["real"]):
                    continue
                paths[x].add((q, history))
                if q == store:
                    history = "bound"
                if q in exits:
                    if history != "bound":
                        return
                    history = "ended"
                work.extend((t[0], history) for t in b.blocks[q]["targets"])
        for x in branches:
            other = paths[next(iter(branches - {x}))]
            if (all((e, "bound") in paths[x] for e in exits)
                    and not any(q == store or q in exits for q, _ in other)
                    and any((q, "skipped") in other for q, state in paths[x] if state == "ended")):
                return set(ends)


def inspect(d):
    bodies = {}
    for m in d.marks:
        claim = any(re.match(r"If [\w]+ is bound, ", s) for s in m.words)
        if not claim and (not d.hir["test"] or not m.binding or m.role != "dot"
                          or not any(w == m.column + tail for w, tail in zip(
                              m.words, (" goes out of scope.", " leaves scope.")))):
            continue
        proof = None
        if m.binding and m.binding.body in d.bodies:
            k = m.binding.body
            if k not in bodies:
                bodies[k] = Body(d, d.bodies[k], [])
            proof = conditional(bodies[k], m)
        if claim or proof:
            for style, tail in enumerate((" goes out of scope.", " leaves scope.")):
                expected = f"If {m.column} is bound, {m.column}" + tail
                if not proof or m.words[style] != expected:
                    d.flag(m, "conditional binding", [sorted(proof or ()), expected], style)
                else:
                    d.stats["conditional binding"] += 1
