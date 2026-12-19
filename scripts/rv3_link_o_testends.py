"""Loan ends in a selected pattern, a later condition or a match guard.

The mark can be on the incoming lane while the instruction is outside
the body of that arm. Prove the nesting and the actual preceding switch
before accepting a binding or a call in that part of the HIR.
"""
from rv3_borrows import erased, issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, on_site, qualifier, resolved_use
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference
from rv3_link_o_arrivals import earlier_none
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_possible import distinct, origin
from rv3_observe import only, quote
from rv3_paths import joint, outcomes, written_row
from rv3_transfers import payload, using


def denotation(b, i, m):
    q = b.events[i]
    p = q["place"]
    l = p["local"]
    key = m.binding
    site = b.site(i)
    if (not binding(b, key, l) or site["macros"] or site["span"] != site["callsite"]
            or not (label := access_name(b, i, m)) or m.column != label.lstrip("*")):
        return
    x, y = site["span"]
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] <= y
               and h[5:7] == (key.start, key.stop) and h[-1] == key.name)
    if not use or not resolved_use(b, l, list(use[:2]), True):
        return
    steps = p["projection"]
    if steps[:1] == ["deref"]:
        if not (b.v[l]["ref"] or b.v[l]["ty"].startswith("std::boxed::Box<")):
            return
        steps = steps[1:]
    if len(steps) != len(q["fields"]):
        return
    span = use[:2]
    for step, field in zip(steps, q["fields"], strict=True):
        part = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == span
                    and x <= h[0] < span[1] < h[1] <= y)
        if (not isinstance(step, dict) or set(step) != {"field"} or not part or str(part[-1]) != field
                or field.isdecimal() and str(step["field"]) != field):
            return
        span = part[:2]
    return label


def extraction(b, n, pattern, case):
    """An actual transfer or Ref from the selected payload at this point."""
    e = b.events[n]
    a = only(b.peers(e["at"], "Assignment"))
    if a is None or b.site(a) != b.site(n):
        return
    write = b.events[a]
    dst = write["place"]
    v = b.v[dst["local"]]
    if (write["successor"] is not None or dst["projection"] or not v["user"]
            or not b.root(dst["local"]) or v["guard_ref"] or v["source"]["span"] != b.site(n)["span"]
            or not v.get("pattern") or tuple(v["pattern"]["span"]) != pattern
            or v["ty"] != erased(write["type"])):
        return
    if write["op"] == "Ref":
        j = issued(b, a)
    else:
        j = using(b, a)
        if (j is None or b.events[j]["k"] not in ("Copy", "Move")
                or erased(b.events[j]["type"]) != v["ty"]):
            return
    if j is None or b.site(j) != b.site(n) or not (member := payload(b, j)):
        return
    chosen, _, variant, field, rest = member
    if (case != chosen or variant["arity"] != 1 or field or rest or b.events[j]["fields"] != ["0"]):
        return
    return [a, j]


def from_test(b, n, leg, read, test):
    """Return the HIR pattern and any later condition containing the end."""
    x, y = b.site(n)["span"]
    left, right = b.site(read)["span"], b.site(test)["span"]
    if leg[-1] == "if":
        let = only(h for h in b.d.hir["test"] if h[4] == b.owner
                   and h[6:8] == tuple(left) and h[10:12] == tuple(right)
                   and leg[8] <= h[0] < h[1] <= leg[9])
        if let:
            if let[6] <= x < y <= let[7]:
                return let[6:8], False
            if let[1] < x < y <= leg[9]:
                return let[6:8], True
    elif (leg[-1] == "match" and left[0] == leg[4] and right[0] >= left[0]
          and right[1] == left[1] <= leg[8]):
        if leg[8] <= x < y <= leg[9]:
            return leg[8:10], False
        if leg[9] < x < y <= leg[0]:
            return leg[8:10], True


def location(b, n, m, cases):
    if (not m.lane or b.d.stroke_lanes.get(m.id) != m.lane
            or not on_site(b, n, m, anchor=False) or on_site(b, n, m)):
        return
    segs = m.lane.split("/")
    leg = b.d.legs.get((b.owner, segs[-1]))
    if (not leg or leg[-1] not in ("if", "match") or leg[-1] == "if" and not segs[-1].endswith(".0")
            or any(not (outer := b.d.legs.get((b.owner, part)))
                   or not outer[0] <= leg[4] < leg[5] <= outer[1] for part in segs[:-1])):
        return
    via, patterns, later = [], [], []
    for case in cases:
        proof = decision(b, *case[2:4])
        if not proof or proof[0] != case:
            return
        read, test = proof[1]
        via.extend((read, test))
        if case[0] != "variant":
            continue
        if case[1] == "Some" and earlier_none(b, n, test):
            return
        slot = from_test(b, n, leg, read, test)
        if slot:
            pattern, past = slot
            (later if past else patterns).append((pattern, case))
    x, y = b.site(n)["span"]
    if patterns:
        if len(patterns) != 1:
            return
        pattern, case = patterns[0]
        taken = extraction(b, n, pattern, case)
        if taken and b.events[n]["successor"] == [b.events[n]["at"][0], b.events[n]["at"][1] + 1]:
            return "pattern binding", [*via, *taken]
        return
    if not later:
        return
    if leg[-1] == "match":
        if not only(g for g in b.d.hir["guard"] if g[4] == b.owner and f"{g[5]}.{g[6]}" == segs[-1]
                    and g[7:9] == leg[8:10] and g[0] <= x < y <= g[1]):
            return
        mode = "match guard"
    else:
        mode = "later condition"
    c = call(b, n)
    if (c and c.written and c.site == b.site(n) and c.written[:2] == (x, y)
            and c.block["end"] == b.events[n]["at"] and c.block.get("call_source") == "Normal"
            and c.block["callee"] == b.events[c.result]["callee"]
            and b.events[c.result]["successor"] == b.events[n]["successor"]):
        return mode, [*via, c.result]


def describes(b, cases, head, mode):
    if not head:
        return mode == "later condition" and len(cases) == 1
    if head == "In the Some arm, ":
        return len(cases) == 1 and cases[0][:2] == ("variant", "Some")
    if head.startswith("When ") and head.endswith(", "):
        terms = head[5:-2].split(" and ")
        return len(terms) == len(cases) and joint(b, cases, terms)


def separate_call(b, n, m, full, short):
    """A call named in both styles can distinguish two cuts on one row.

    A pattern's generic 'here' gets no such disambiguation. In
    particular, two returns from the same method still compete.
    """
    if not full.startswith("when ") or not short.startswith(" on return from "):
        return False
    other = False
    for j in b.kind["LoanEnd"]:
        e = b.events[j]
        if j == n or e["place"] != b.events[n]["place"] or written_row(b, j) != m.line:
            continue
        phrases = list(end_phrases(b, j))
        if e["at"] == b.events[n]["at"] or any(x == full or y == short for x, y in phrases):
            return False
        if e["loan"] != b.events[n]["loan"] and phrases:
            other = True
    # A switch and the later exit of the same loan alone belong to
    # the paired Option reader, including when either caption is lost.
    return other


def proof(b, i, n):
    e = b.events[n]
    cases = outcomes(b, e["at"][0])
    if not cases or "" not in names(b, i, n):
        return
    kind = "immutable" if b.events[i]["kind"] == "Shared" else "mutable"
    for t in b.participants[e["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end
                or m.line != written_row(b, n) or not (where := location(b, n, m, cases))
                or not (subject := denotation(b, i, m))):
            continue
        mode, via = where
        start = "[Tt]he " + quote(kind + " borrow of " + subject + " ends")
        for full, short in end_phrases(b, n):
            hit = t.match(start + quote(" " + full + "."), start + quote(short + "."),
                          context=qualifier(b, n))
            if hit and unique(t, hit):
                head = t.words[0][hit[1][0]][0]
                if describes(b, cases, head, mode) and (distinct(b, i, n, m, head, "")
                        or mode != "pattern binding" and separate_call(b, n, m, full, short)):
                    yield hit, mode, via


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or not b.root(e["place"]["local"])
                or b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"]
                or edges(b, e["at"]) != [tuple(e["successor"])]):
            continue
        i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
        if (i is None or not (via := origin(b, i, n)) or reference(b, i) != via[1]
                or not continuous(b, i, n) or contrary(b, n)):
            continue
        item = only(proof(b, i, n))
        if item:
            hit, mode, steps = item
            b.record([n], [hit], "loan ends in " + mode, via=[*via, *steps])
