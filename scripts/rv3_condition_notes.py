"""Check two details of conditional captions on the pointer surface.

A declaration note belongs to a particular binding. In a tuple of
question expressions, preparing the first payload and actually
initializing the field occur under different conditions. Require the
whole pair of sentences, independently of the producer's vocabulary,
record order, type descriptions, and marks.
"""
import re
from rv3_contact import column, declaration_name, on_site
from rv3_link_offers import member
from rv3_link_prepared_refs import anchored, initializer
from rv3_observe import Body, only, pointer_targets, statement
from rv3_paths import backward, check_path, outcomes
from rv3_question_paths import branches, chain, decode
from rv3_scope_exits import forced
from rv3_transfers import payload, using
from rv3_words import clauses


def operand(b, put, pos):
    """Read backwards from one tuple slot via fresh temporaries.
    The switch, the payload's downcast and the HIR member must
    identify the same question, even when the operands look alike."""
    site = b.events[put]["at"]
    n = only(i for i in b.peers(site, ("Move", "Copy")) if b.events[i]["ordinal"] == pos)
    if n is None or not (span := member(b, put, n)):
        return
    seen = set()
    while n not in seen:
        seen.add(n)
        e = b.events[n]
        if e["k"] == "Move" and not e["move_out"]:
            return
        if e["place"]["projection"]:
            data = payload(b, n)
            if not data:
                return
            case, index, variant, field, rest = data
            test = decode(b, case)
            if (index == field == 0 and not rest and test and test.success
                    and test.span == span and test.leg == e["at"][0]
                    and b.events[test.call]["place"]["local"] == e["place"]["local"]
                    and b.reaches(test.call, n)):
                return test, n
            return
        write = b.definition(n)
        if write is None or b.events[write]["k"] != "Assignment":
            return
        s = b.site(write)
        n = using(b, write)
        if (n is None or b.site(n) != s or s["macros"] or s["lowering"]
                or list(span) != s["span"] or s["span"] != s["callsite"]):
            return


def prepared(b, m):
    """The first success carries the value, the second enables the
    store. Both residual exits have to bypass the store."""
    key = m.binding
    l = key.local
    put = only(b.defs[l])
    if (put is None or b.events[put]["k"] != "Assignment"
            or (b.events[put].get("aggregate") or {}).get("kind") != "tuple"
            or b.events[put]["aggregate"]["arity"] != 2
            or not initializer(b, put, key) or not anchored(b, m)
            or m.column != key.name + ".0" or column(b, l, m, field=True) != m.column
            or not on_site(b, put, m)):
        return
    a = operand(b, put, 0)
    c = operand(b, put, 1)
    if not a or not c:
        return
    first, last = a[0], c[0]
    goal = b.events[put]["at"][0]
    if (chain(b, last) != [first, last] or not forced(b, last.leg, goal)
            or not forced(b, first.leg, b.events[last.call]["at"][0])
            or first.row != m.line or first.span[1] > last.span[0]):
        return
    exits = []
    for test in (first, last):
        fail = only(t for t in branches(b) if t.call == test.call and not t.success)
        if (not fail or fail.split != test.split or fail.leg == test.leg
                or backward(b, goal, test.split) != test.leg):
            return
        exits.append(fail.leg)
    name = m.column
    expected = [
        f"When ? succeeds, this prepares the success value from ? for {name} if the assignment is reached. "
        f"After two ? operations succeed, {name} receives the success value from ?.",
        f"When ? succeeds, the success value from ? prepared for a possible assignment to {name}. "
        f"After two ? operations succeed, store the success value from ? in {name}."
    ]
    if m.words == expected:
        return (put, a[1], c[1], *exits)


note = re.compile(r".+ (?:was declared on|from) L[1-9][0-9]*(?::C[1-9][0-9]*)?\.")


def declaration(b, m, parts):
    key = m.binding
    label = key.name
    if (m.column != label or b.root(key.local) != label
            or b.binding(m, m.handle) != key or m.line != key.line
            or not all(len(seq) >= 2 for seq in parts)):
        return
    which = declaration_name(b, key, m.handle, label, note=m)
    if not which:
        return
    where = which[len(label)+1:-1]
    lead = parts[0][-1][0]
    if (not lead or [seq[-1] for seq in parts] != [
            (lead, f"{label} was declared on {where}."), (lead, f"{label} from {where}.")]
            or any(not any(p == lead for p, _ in seq[:-1]) for seq in parts)):
        return
    i = only(n for n in b.defs[key.local] if b.events[n]["k"] == "Assignment"
             and not b.events[n]["place"]["projection"] and on_site(b, n, m))
    if i is not None and check_path(b, i, m, lead):
        return (i, lead)


def inspect(d):
    d.conditional_notes = {}
    bodies = {}
    targets = None
    for m in d.marks:
        if m.role != "dot" or not m.hit:
            continue
        prepare = any("prepares the success value from ? for " in s
                      or "success value from ? prepared for a possible" in s for s in m.words)
        if not prepare and " was declared on " not in m.words[0]:
            continue
        parts = [list(map(statement, clauses(s))) for s in m.words]
        if not prepare and not any(p and note.fullmatch(s) for seq in parts for p, s in seq):
            continue
        if targets is None:
            targets = list(pointer_targets(d))
        proof = None
        if (m.binding and m.binding.body in d.bodies and m.line == m.end
                and d.on_branch(m) and m.endpoints == (m.handle, None)):
            k = m.binding.body
            if k not in bodies:
                bodies[k] = Body(d, d.bodies[k], targets)
            b = bodies[k]
            proof = prepared(b, m) if prepare else declaration(b, m, parts)
        what = "tuple question preparation" if prepare else "conditional declaration"
        if not proof:
            d.flag(m, what, parts)
            continue
        d.stats[what] += 1
        for seq in parts:
            for p, s in (seq[:1] if prepare else seq[-1:]):
                d.conditional_notes[m.id, p+s] = (what, proof)
