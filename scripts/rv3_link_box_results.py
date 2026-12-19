"""Box contents supplied to another owner or returned by value.

The now-unreadable contents and the still-owned Box are separate facts.
The layout of the payload at that binding decides whether the reader
may cite an allocation. A caller arrow needs the actual result place.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors, on_site
from rv3_link_box_contents import boxed, evidence, payload, source, state
from rv3_link_branch_products import record
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_transfers import noncopy


def result(b, w):
    e = b.events[w]
    out = b.v[0]
    span = b.site(w)["span"]
    return (e["place"] == dict(local=0, projection=[]) and b.raw["kind"] == "Fn"
            and b.owner == b.body and only(b.defs[0]) == w and e["successor"] is None
            and not e["fields"] and not e["unsize_slice"] and not out["ref"]
            and not out["copy_type"] and out["needs_drop"] and e["repr"]["glue"]
            and out["ty"] == erased(e["type"]) and not b.site(w)["macros"]
            and b.site(w)["callsite"] == span and not b.site(w)["lowering"]
            and only(h for h in b.d.hir["tail"] if list(h[:2]) == span and h[2] == h[3])
            and only(h for h in b.d.hir["body"] if h[4] == b.owner and h[0] < span[0] < span[1] < h[1]))


def returned_field(b, i, k):
    if not b.scratch(k):
        return
    j = sole(b, i, READS)
    if j is None or b.definition(j) != i or not b.reaches(i, j) or not path_to(b, i, j):
        return
    r = b.events[j]
    u = b.events[i]
    if (not noncopy(r) or r["op"] != "Aggregate" or r["ordinal"] != 0 or r["fields"]
            or r["place"] != u["place"] or r["type"] != u["type"] or r["repr"] != u["repr"]):
        return
    a = only(b.peers(r["at"], "Assignment"))
    if (a is None or not result(b, a) or inputs(b, a) != {0: j} or b.site(j) != b.site(a)
            or member(b, a, j) != tuple(b.site(i)["span"])):
        return
    agg = b.events[a]["aggregate"]
    ty = b.events[a]["type"]
    if (ty == "std::option::Option<std::string::String>"
            and agg == dict(kind="enum", adt="Option", name="Some", arity=1, variant=1,
                            fields=["0"], constants=[], destructor=False)):
        return j, a, "the String in the return value"
    if ty == "[std::string::String; 1]" and agg == dict(kind="array", arity=1, constants=[]):
        return j, a, "element 0 of the return value"
    if ty == "(std::string::String, i32)" and agg == dict(kind="tuple", arity=2, constants=[1]):
        return j, a, "the first field of the return value"


def constant(b, a, m):
    for t in b.lines[m.line]:
        mark = t.m
        if (mark.role != "arrow" or mark.endpoints != (None, None) or mark.symbols != ("return", "caller")
                or mark.lane or mark.end != m.line or not on_site(b, a, mark)
                or mark.words != ["A constant goes into the second field of the return value.",
                                  "The second field of the return value receives a constant."]):
            continue
        hit = t.match(*map(quote, mark.words))
        if hit:
            yield hit


def ownership(b, n, l, m, src):
    for t, name in anchors(b, l):
        d = t.m
        if (d.handle != m.endpoints[0] or d.symbols != (m.symbols[0], "") or d.lane
                or name != src[1:] or not dot(b, n, d) or d.binding != b.binding(m, d.handle)
                or not check_path(b, n, d, "")):
            continue
        text = [f"The caller receives ownership of {src} on return.", f"Give the caller ownership of {src}."]
        if d.words == text:
            hit = t.match(*map(quote, text))
            if hit:
                yield hit


def returns(b, i, n, l, k):
    if b.events[n]["type"] != "std::string::String":
        return
    if k == 0 and result(b, i):
        a, goal, extra = i, "the return value", []
    else:
        route = returned_field(b, i, k)
        if not route:
            return
        j, a, goal = route
        extra = [j, a]
    for t in b.overlays[0, l]:
        m = t.m
        name = source(b, n, l, m)
        if (not name or m.endpoints[1] is not None or m.symbols[1] != "caller" or not on_site(b, a, m)
                or not check_path(b, n, m, "") or not check_path(b, a, m, "")):
            continue
        src = "*" + name
        first = f"Move from {src} to {goal}."
        reason = ["This String value isn’t Copy.", src + " has a non-Copy type."]
        if m.words != [first + " " + word for word in reason]:
            continue
        hit = t.match(*([quote(first), quote(word)] for word in reason))
        lost = state(b, n, l, m, name, "")
        if not hit or not lost:
            continue
        hits = [hit, *lost]
        unbound = {}
        if k == 0:
            dest = only(ownership(b, n, l, m, src))
            if not dest:
                continue
            hits.append(dest)
        elif b.events[a]["aggregate"]["constants"]:
            second = only(constant(b, a, m))
            if not second:
                continue
            # A constant has no source binding. Only the checked
            # return arrow to this second slot has no endpoints.
            unbound[second[0]] = "arrow"
            hits.append(second)
        yield hits, extra, unbound


def box_results(b):
    for i in b.kind["Assignment"]:
        data = payload(b, i, nominal=True)
        if data:
            proof = only(evidence(b, i, *data))
            if proof:
                hits, extra, via = proof
                record(b, [data[0], i, *extra], hits, "transfer of a non-Copy payload at its Box layout", via)
        elif direct := boxed(b, i):
            proof = only(returns(b, i, *direct))
            if proof:
                hits, extra, unbound = proof
                ids = [direct[0], i, *extra]
                claims = [j for j in ids if not b.reasons[j] and not b.rows[j]["rule"]]
                if claims:
                    b.record(claims, hits, "Box contents in a proven result position",
                             via=[j for j in ids if j not in claims], unbound=unbound)
