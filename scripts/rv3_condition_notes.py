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
from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets, statement
from rv3_paths import backward, check_path, outcomes, scope_headings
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
        if write is None and e["op"] == "Use":
            # The question desugaring binds its Continue value in
            # a user slot. Require rustc's lowered pattern and
            # introducer, including the exact operator token.
            l = e["place"]["local"]
            v = b.v[l]
            pat = v.get("pattern") or {}
            intro = v.get("introducer") or {}
            if (not v["user"] or v["arg"] or v["guard_ref"]
                    or v["source"]["span"] != list(span) or pat.get("span") != list(span)
                    or intro.get("span") != [span[1]-1,span[1]]
                    or any(s.get("lowering") != ["Desugaring(QuestionMark)"]
                           or s["macros"] or s["callsite"] != s["span"] for s in (pat, intro))):
                return
            write = only(b.defs[l])
            if (write is None or b.events[write]["place"] != e["place"]
                    or not b.reaches(write, n)):
                return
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


def guard_tail(b, i, lead):
    """A block guard tests its final expression. Check the actual
    comparison, the pattern it guards and the committed transfer."""
    n = using(b, i)
    hit = payload(b, n) if n is not None else None
    if not hit or hit[1] or hit[4]:
        return False
    case = hit[0]
    goal = b.events[i]["at"][0]
    yes = only(c for c in outcomes(b, goal) if c[:2] == ("bool", True)
               and forced(b, c[3], goal) and case in outcomes(b, c[2]))
    if yes is None:
        return False
    switch = b.blocks[yes[2]]
    site = b.sites[loc(switch["end"])]
    start, stop = b.site(i)["span"]
    guard = only(g for g in b.d.hir["guard"] if g[4] == b.owner
                 and list(g[:2]) == site["span"] and g[7] <= start < stop <= g[8])
    if (not guard or guard[:4] not in b.d.hir["block"] or site["macros"]
            or site["span"] != site["callsite"] or site["lowering"]):
        return False
    test = only(q for q in b.peers(switch["end"], "Move", switch["tested"])
                if b.events[q]["op"] == "SwitchInt")
    writer = b.definition(test) if test is not None else None
    if writer is None:
        return False
    op, src = b.events[writer], b.site(writer)
    a, z = src["span"]
    if (op.get("op") != "Operator" or op.get("type") != "bool"
            or op.get("operator") not in ("Eq", "Ne", "Lt", "Le", "Gt", "Ge")
            or src["macros"] or src["lowering"] or src["span"] != src["callsite"]
            or not guard[0] < a < z < guard[1]
            or not any(t[:2] == (a,z) for t in b.d.hir["tail"])
            or not only(t for t in b.d.hir["operation"] if t[4] == b.owner
                        and t[:2] == (a,z) and t[-1] == "binary")):
        return False
    return lead == f"When matching {case[1]} and {b.source(writer)}, "


def tuple_arm(b, n, end, m, lead):
    """A payload binding in a pair pattern. Recover both variant names
    from the selected discriminant edges, in field order. Check the
    actual borrow against the payload of one of those two variants."""
    key = m.binding
    pat = b.v[key.local].get("pattern") or {}
    arm = only(t for t in b.d.hir["leg"] if t[4] == b.owner and t[-1] == "match"
               and list(t[11:13]) == pat.get("span") and t[11] <= key.start < key.stop <= t[12]
               and t[1] == b.site(end)["span"][1])
    if (not arm or pat["macros"] or pat["lowering"] or pat["span"] != pat["callsite"]
            or any(g[4:7] == arm[4:7] for g in b.d.hir["guard"])
            or b.site(n)["span"] != [key.start, key.stop] or not on_site(b, n, m)
            or b.events[n].get("op") != "Ref" or not b.reaches(n, end)):
        return
    borrow = only(j for j in b.peers(b.events[n]["at"], "Borrow")
                  if b.events[j].get("store") == b.events[n]["place"])
    if borrow is None:
        return
    goal = b.events[n]["at"][0]
    tests = outcomes(b, goal)
    if len(tests) != 2 or tests != outcomes(b, b.events[end]["at"][0]):
        return
    first = only(t for t in tests if any(q[2] == t[3] for q in tests if q != t))
    last = only(t for t in tests if t != first)
    if (not first or not last or last[3] != goal or first[3] != last[2]
            or backward(b, last[2], first[2]) != first[3]):
        return
    variants = {}
    payloads = []
    slots = set()
    for kind, name, split, leg, tag in tests:
        if kind != "variant" or backward(b, goal, split) != leg:
            return
        event = b.events[tag]
        place = event.get("input") or {}
        fields = place.get("projection", [])
        if (len(fields) != 2 or fields[1] != "deref" or not isinstance(fields[0], dict)
                or fields[0].get("field") not in (0, 1)):
            return
        slots.add(place["local"])
        variant = only(v for v in event["variants"] if v["name"] == name)
        if (not variant or any(q["local"] != place["local"]
                or q["projection"][:3] != fields + [{"downcast": variant["index"]}]
                for q in variant["parts"])):
            return
        payloads.extend(variant["parts"])
        variants[fields[0]["field"]] = name
    slot = only(slots)
    pair = only(b.defs[slot]) if slot is not None else None
    if (len(variants) != 2 or b.events[borrow]["place"] not in payloads or pair is None
            or not b.scratch(slot) or b.events[pair]["place"]["projection"]):
        return
    aggregate = b.events[pair].get("aggregate") or {}
    x, y = b.site(pair)["span"]
    if (aggregate.get("kind") == "tuple" and aggregate.get("arity") == 2
            and arm[7] <= x < y <= arm[11] and all(b.site(t[4])["span"] == [x, y]
                and b.reaches(pair, t[4]) and b.sites[loc(b.blocks[t[2]]["end"])]["span"] == [arm[7], y]
                for t in tests)
            and lead == f"In the ({variants[0]}, {variants[1]}) arm, "):
        return n, end, borrow, pair, tests[0][4], tests[1][4]


def closing_note(b, m, lead):
    """A scope-end dot may identify a declaration on an earlier row.
    Prove the lexical end of that binding, even after a value was
    moved out. The declaration does not imply a surviving value."""
    key = m.binding
    n = only(b.defs[key.local])
    end = only(j for j in b.users[key.local] if b.events[j]["k"] == "ScopeEnd")
    if (n is None or end is None or b.events[n]["k"] != "Assignment"
            or b.events[n]["place"]["projection"] or b.events[n]["place"] != b.events[end]["place"]
            or not on_site(b, end, m) or list(scope_headings(m)) != [[(lead, "")]] * 2):
        return
    put, stop = b.site(n), b.site(end)
    if any(s["macros"] or s["lowering"] or s["callsite"] != s["span"] for s in (put, stop)):
        return
    if key.line == m.line:
        return tuple_arm(b, n, end, m, lead)
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and h[6:10] == b.d.decls.get(key) and h[10:12] == (key.start, key.stop)
                and h[:2] == tuple(put["span"]))
    if (not init or not key.line < m.line or not only(r for r in b.d.hir["block"]
            if r[0] < init[6] < init[7] <= stop["span"][0] < r[1] == stop["span"][1])):
        return
    a, i = b.events[n]["at"]
    z, j = b.events[end]["at"]
    tests = outcomes(b, a)
    if (len(tests) == 1 and tests == outcomes(b, z) and tests[0][0] == "bool"
            and forced(b, tests[0][3], a) and forced(b, a, z) and (a != z or i < j)
            and check_path(b, n, m, lead) and check_path(b, end, m, lead)):
        return n, end, tests[0][2]


def declaration(b, m, parts):
    key = m.binding
    label = key.name
    if (m.column != label or b.root(key.local) != label
            or b.binding(m, m.handle) != key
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
    if m.line == key.line and i is not None and (check_path(b, i, m, lead) or guard_tail(b, i, lead)):
        return (i, lead)
    return closing_note(b, m, lead)


def inspect(d):
    d.conditional_notes = {}
    bodies = {}
    targets = None
    for m in d.marks:
        if m.role != "dot" or not m.hit:
            continue
        # The staged initializer of a scalar can also say "prepares"
        # before binding. The separate tuple claim names a possible
        # assignment and a field. Check either style independently.
        prepare = any("success value from ? prepared for a possible" in s
                      or ("prepares the success value from ? for " in s
                          and ("if the assignment is reached." in s or "." in m.column))
                      for s in m.words)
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
                d.conditional_notes[id(m), p+s] = (what, proof)
