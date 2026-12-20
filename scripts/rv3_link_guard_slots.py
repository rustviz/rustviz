"""Read the immutable view the compiler supplies during a match guard.

A binding on the successful edge and the guard slot have different
locals. Require the actual GuardView, its loan, the exact pattern
definition, and a successful transfer of the same projected operand.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_contact import access_name, column, lane
from rv3_inventory import region_points
from rv3_link_branch_products import condition
from rv3_link_guards import origin, selected_lane
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_transfers import using


def success(b, i, a, g, name):
    q = b.events[i]
    for u in b.kind["Assignment"]:
        store = b.events[u]
        l = store["place"]["local"]
        v = b.v[l]
        pattern = v.get("pattern")
        if (not pattern or pattern["macros"] or pattern["span"] != list(g[7:9])
                or pattern["callsite"] != pattern["span"] or v["guard_ref"] or b.root(l) != name
                or store["place"]["projection"] or b.site(u) != b.site(i)):
            continue
        k = using(b, u)
        if k is None or not b.reaches(a, u):
            continue
        read = b.events[k]
        if (read["place"] == q["place"] and read["fields"] == q["fields"]
                and read["copy_type"] == v["copy_type"] == (read["k"] == "Copy")
                and bool(read["move_out"]) == (read["k"] == "Move")
                and erased(read["type"]) == erased(store["type"]) == v["ty"]
                and b.v[q["store"]["local"]]["ty"] == "&" + v["ty"]):
            yield u, k


def view_pair(b, n):
    e = b.events[n]
    slot = e["place"]
    l = slot["local"]
    v = b.v[l]
    i = only(j for j in b.peers(e["at"], "Borrow") if b.events[j]["store"] == slot)
    name = b.root(l)
    if (i is None or not name or slot["projection"] or not v["guard_ref"] or not v["immutable_ref"]
            or only(b.peers(e["at"], "GuardView", slot)) != n):
        return
    q = b.events[i]
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or q["loan"] is None or q["kind"] != "Shared"
            or tuple(e["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))
            or only(b.defs[l]) != a):
        return
    s = b.site(n)
    x, y = s["span"]
    g = only(u for u in b.d.hir["guard"] if u[4] == b.owner and u[7] <= x < y <= u[8])
    debug = only(d for d in v["names"] if d["place"] == slot and d["name"] == name)
    if (not debug or debug["source"] != s or not g or s["macros"] or s["span"] != s["callsite"]
            or s != b.site(i) or s != b.site(a)
            or v["source"] != s or b.source(n) != name or not only(
                h for h in b.d.hir["binding"] if h[:2] == (x, y) and h[4] == name)
            or not only(h for h in b.d.hir["definition"] if h[:2] == (x, y)
                        and h[4] == b.owner and h[-1] == name)):
        return
    arm = b.d.legs.get((b.owner, f"{g[5]}.{g[6]}"))
    if (not arm or arm[-1] != "match" or arm[8:10] != g[7:9] or not g[8] <= g[0] < g[1] <= arm[0]):
        return
    match = only(success(b, i, a, g, name))
    if match:
        return i, a, g, name, *match


def guard_note(t, left, right, cue, brief=None):
    def correct(m, seq, start, width):
        return not any(p for p, _ in seq[start+1:start+width])
    hit = t.match(left, right, context=correct)
    if not hit:
        return
    for seq, (k, _), prefix in zip(t.words, hit[1:], (cue, cue if brief is None else brief), strict=True):
        if seq[k][0] != prefix or seq.count(seq[k]) != 1:
            return
    return hit


def anonymous(b, n, t, i, name, put):
    m = t.m
    l = b.events[put]["place"]["local"]
    v = b.v[l]
    x, y = b.site(n)["span"]
    if (not m.binding or (m.binding.start, m.binding.stop) != (x, y)
            or not (label := column(b, l, m)) or m.binding.name != name or (x, y) not in b.d.tokens[m.handle]):
        return
    choices = outcomes(b, b.events[i]["at"][0])
    cue = ""
    if choices:
        proof = origin(b, n)
        if (not proof or not proof[5] or proof[3] != name or len(choices) != 1
                or choices[0][:2] != ("variant", proof[5])):
            return
        cue = f"In the {proof[5]} arm, "
    intro = "the" if cue else "The"
    head = quote(f"{intro} guard borrows the value matched by {label} immutably.")
    if v["copy_type"]:
        if cue:
            return
        return guard_note(t, [head, quote(f"You can’t assign to {label} inside the guard.")],
                          [quote(f"{label} is immutably borrowed."), quote(f"No assignment to {label}.")],
                          "", brief="In the guard, ")
    return guard_note(t, [head, quote(f"You can’t move {label} or assign to it inside the guard.")],
                      quote(f"{intro} guard’s immutable borrow prevents moving or reassigning {label}."), cue)


def projected(b, n, t, i, name, read):
    q = b.events[i]
    p = q["place"]
    l = p["local"]
    m = t.m
    steps = p["projection"]
    if not m.lane or not column(b, l, m, field=True):
        return
    cues = ("", "On this path, ")
    if not steps:
        src = column(b, l, m)
        if (not src or b.v[l]["ty"] != erased(b.events[read]["type"])
                or not condition(b, n, m, "On each pass, ")):
            return
        return guard_note(t, [quote(f"the guard borrows {src} immutably for {name}."),
                              quote(f"You can’t reassign {src} during the guard.")],
                          quote(f"the guard borrows {src} immutably for {name}, preventing reassignment."),
                          "On each pass, ")
    if all(isinstance(step, dict) and "field" in step for step in steps):
        src = access_name(b, i, m)
        if not src or src != m.column:
            return
    elif len(steps) == 1 and isinstance(steps[0], dict) and "constant_index" in steps[0]:
        index = steps[0]["constant_index"]
        size = index["min_length"]
        offset = size - index["offset"] if index["from_end"] else index["offset"]
        ty = erased(b.events[read]["type"])
        if (not column(b, l, m) or b.v[l]["ty"] != f"[{ty}; {size}]"
                or q["fields"] or not 0 <= offset < size):
            return
        src = f"{m.column}[{offset}]"
    elif (proof := origin(b, n)) and proof[3] == name and proof[5] == "Some" and column(b, l, m):
        src = proof[4] + m.column
        cues = ("On this path, ", "When both tests match Some, ")
    else:
        return
    for cue in cues:
        if cue and not condition(b, n, m, cue):
            continue
        intro = "the" if cue else "The"
        hit = guard_note(t, quote(f"{intro} guard’s immutable borrow of {src} for {name} prevents reassignment."),
                         quote(f"{intro} guard borrows {src} immutably for {name}, preventing reassignment."), cue)
        if hit:
            return hit


def reading(b, n):
    pair = view_pair(b, n)
    if not pair:
        return
    i, a, g, name, put, read = pair
    l = b.events[i]["place"]["local"]
    for t in b.lines[written_row(b, n)]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
                or not b.d.on_branch(m) or not selected_lane(b, g, m, g[6]) or not lane(b, n, m, anchor=False)):
            continue
        if b.root(l):
            hit = projected(b, n, t, i, name, read)
        elif b.scratch(l):
            hit = anonymous(b, n, t, i, name, put)
        else:
            continue
        if hit:
            return hit, (i, a, put, read)


def guard_slots(b):
    for n in b.kind["GuardView"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        proof = reading(b, n)
        if proof:
            hit, via = proof
            b.record([n], [hit], "guard slot for the selected binding", via=via)
        else:
            # Binding caption includes both normal endpoints. This
            # registration covers the view alone.
            from rv3_cut_guards import guard
            both = guard(b, n)
            if both:
                (_, i, *ends), hits, via = both
                b.record([n], hits, "guard slot for the selected binding", via=(i, *via, *ends))
                from rv3_link_cut_commit import returned
                returned(b, n, both)
