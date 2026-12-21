"""Transfer out of an owned closure field, into the return place or a let.

The inner move and the earlier move into the closure are separate.
Read only the sentence explicitly about the inner body. For a local,
also require that local's own receipt naming the captured operand.
"""
from rv3_borrows import erased
from rv3_closure_moves import attached, empty, fields, source
from rv3_contact import anchors
from rv3_departures import routes
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy, using


INSIDE = "Inside the closure, "


def owned(b, i, n, slot):
    e, read = b.events[i], b.events[n]
    a = slot.outer
    made = a.events[slot.build]
    member = (inputs(a, slot.build) or {}).get(0)
    if (member is None or made["aggregate"]["arity"] != 1 or not noncopy(a.events[member])
            or b.v[1]["ref"] or not b.v[1]["needs_drop"] or slot.borrowed
            or slot.place != dict(local=1, projection=[dict(field=0)]) or not source(b, slot, n)
            or read["fields"] != [None] or not noncopy(read) or e["type"] != read["type"]
            or e["repr"] != dict(glue=True, plain=False) or e["repr"] != read["repr"]
            or e["place"]["projection"] or e["fields"] or e["successor"] or e["unsize_slice"] or e["auto_ref"]
            or e["at"][0] != 0 or b.site(n) != b.site(i) or b.site(i)["lowering"]
            or outcomes(b, 0) or empty(b, slot, n) is None):
        return
    key = slot.binding
    start, stop = b.site(n)["span"]
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and start == u[0] < u[1] <= stop)
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or b.source(n) != slot.label):
        return
    arg = a.events[member]
    names = slot.label.split(".")[1:]
    if (arg["repr"] != read["repr"] or arg["fields"] != names or arg["place"]["local"] != slot.binding.local
            or len(arg["place"]["projection"]) != len(names) or erased(arg["type"]) != slot.ty
            or made["auto_ref"] or made["unsize_slice"] or made["fields"] or made["successor"]
            or only(a.peers(made["at"], "Assignment")) != slot.build):
        return
    l = e["place"]["local"]
    v = b.v[l]
    if (not v["needs_drop"] or v["ref"] or v["copy_type"] or v["ty"] != erased(e["type"])
            or only(b.defs[l]) != i or b.raw["source"]["macros"]
            or list(slot.span) != a.site(slot.build)["span"] or a.site(slot.build) != a.site(member)
            or a.site(slot.build)["span"] != a.site(slot.build)["callsite"]):
        return
    if not l:
        return b.site(n)["span"][1] == slot.span[1]
    return v["user"] and b.root(l)


def creation(slot, m):
    a = slot.outer
    path = routes(a.d, a.raw)
    if not path.lane(m, slot.span) or m.lane != a.d.stroke_lanes.get(m.id, ""):
        return False
    strokes = {s.lane for s, _ in a.d.strokes if s.handle == m.handle and s.lane
               and s.role == "branch_line" and s.line <= m.line <= s.end and path.lane(s, slot.span)}
    return strokes == ({m.lane} if m.lane else set())


def loss(b, slot, n, t, local):
    m = t.m
    if (not attached(b, slot, n, m) or not creation(slot, m)
            or m.symbols[1] or m.symbols[0].partition("@")[0] != m.column):
        return
    label = slot.display(m)
    text = "move from the captured " + label + ("." if local else " to the return value.")
    tail = "left to drop from the captured " + label + " on return."
    ends = ["nothing is "+tail, "nothing "+tail]
    positions = [only(j for j, pair in enumerate(seq) if pair == (INSIDE, text)) for seq in t.words]
    j = positions[0]
    if j not in (0, 2) or positions[1] != j:
        return
    expected = [[], []]
    if j:
        cue = t.words[0][0][0]
        if (slot.ty != "std::string::String" or slot.binding.name != label
                or cue == "On this path, " and not m.lane or not check_path(slot.outer, slot.build, m, cue)):
            return
        expected = [[(cue, label+"’s resource has moved."), ("", f"You can’t use {label}.")],
                    [(cue, label+" moved."), ("", "Unusable.")]]
    for seq, end in zip(expected, ends, strict=True):
        seq.append((INSIDE, text))
        if j or not local:
            seq.append((INSIDE, end))
    if j and len(t.words[0]) == 5:
        expected[0].append(("", "This String value isn’t Copy."))
        expected[1].append(("", label+" has a non-Copy type."))
    if expected == t.words:
        return t.target, [j, 1], [j, 1]


def destination(b, i, slot):
    l = b.events[i]["place"]["local"]
    span = b.site(i)["span"]
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and list(h[:2]) == span)
    if (not init or not init[2] == init[3] == written_row(b, i)
            or not slot.span[0] <= init[6] < init[7] <= slot.span[1]):
        return
    for t, label in anchors(b, l):
        m = t.m
        key = m.binding
        if (not key or key.local != l or key.body != b.body or key.name != b.root(l)
                or (key.start, key.stop) != init[10:12] or init[10:12] not in b.d.tokens[m.handle]
                or b.d.by_definition.get((b.body, *init[10:12])) != key or not dot(b, i, m)
                or m.lane or m.symbols[1] or m.symbols[0].partition("@")[0] != label):
            continue
        kind = "String" if slot.ty == "std::string::String" else "value"
        phrase = f"a {kind} moved from the captured {slot.label}."
        words = [f"{label} now holds {phrase}", f"{label} gets {phrase}"]
        if all(seq and seq[0] == ("", text) and not any("captured " in w or "moved from" in w
                    for _, w in seq[1:]) for seq, text in zip(t.words, words, strict=True)):
            return t.target, [0, 1], [0, 1]


def captured_outputs(b):
    if b.raw["kind"] != "Closure" or b.v[1]["ref"]:
        return
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i] or (n := using(b, i)) is None or not noncopy(b.events[n]):
            continue
        slot = only(f for f in fields(b) if owned(b, i, n, f))
        if not slot:
            continue
        l = b.events[i]["place"]["local"]
        hit = only(q for t in slot.outer.participants[slot.binding.local] if t.m.role == "dot"
                   and (q := loss(b, slot, n, t, l)))
        if not hit:
            continue
        refs = [hit]
        if l:
            receipt = destination(b, i, slot)
            if not receipt:
                continue
            refs.append(receipt)
        b.record([i, n], refs, "move of an owned capture to the return place or a closure local", capture=slot.binding)
