"""Addresses taken in a closure and calls through a captured callable.

The issue is in the inner MIR. The linked token and the declaration are
in the constructor's HIR owner. Join them by the environment operand,
debug projection and inner Ref before reading the explicit body cue.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_captures import inside
from rv3_contact import column, resolved_use
from rv3_inventory import region_points
from rv3_link_address import reaches_call
from rv3_link_call_ends import continuous, move
from rv3_link_capture_methods import placed
from rv3_link_captured import environment
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_destinations import child
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_link_phases import input_call, reservation, uninterrupted
from rv3_link_shared import retires
from rv3_observe import LEND, only, quote
from rv3_paths import outcomes, written_row


def field_use(b, f, i):
    """Exactly one use of this definition in a closure on the marked row."""
    a, key = f.parent, f.binding
    q = b.events[i]
    if (q["place"] != f.place or q["fields"] != [None] or f.through
            or contrary(a, f.creation) or not binding(a, key, key.local)
            or not b.blocks[q["at"][0]]["real"] or b.blocks[q["at"][0]]["cleanup"]
            or outcomes(b, q["at"][0])):
        return
    debug = only(r for r in b.v[1]["names"] if r["place"] == f.place)
    if (not debug or debug["name"] != key.name or debug["source"]["macros"]
            or debug["source"]["span"] != debug["source"]["callsite"]
            or tuple(debug["source"]["span"]) != (key.start, key.stop)):
        return
    site = b.site(i)
    x, z = site["span"]
    row = written_row(b, i)
    creator = a.site(f.creation)
    if (site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or creator["span"] != creator["callsite"] or b.raw["source"]["macros"]
            or not creator["span"][0] < x < z <= creator["span"][1]):
        return
    use = only(u for u in b.d.hir["use"] if u[4] == a.body and u[2:4] == (row, row)
               and u[5:7] == (key.start, key.stop)
               and any(h[0] <= u[0] < u[1] <= h[1] for h in b.d.hir["closure"]))
    if (not use or not x <= use[0] < use[1] == z or use[-1] != key.name
            or not resolved_use(a, key.local, list(use[:2]), True)
            or only(h[:2] for h in b.d.hir["closure"] if h[0] < x < z <= h[1]) != tuple(creator["span"])
            or only(j for j in b.users[1] if b.events[j]["k"] in LEND
                    and b.events[j]["place"] == f.place and written_row(b, j) == row) != i):
        return
    if use[0] != x and not only(h for h in b.d.hir["address"] if h[4] == a.body
                               and h[:4] == (x, z, row, row)):
        return
    return use[:2], x == use[0]


def stage(b, i, f):
    q = b.events[i]
    shared = q["kind"] == "Shared"
    target = q["store"]["local"]
    a = issue_store(b, i)
    # The Ref can also be the single store directly into the closure
    # result. Here the start clause accounts for the borrow only.
    direct = (not target and shared and q["loan"] is None and q["at"] == [0, 0]
              and b.blocks[0]["end"] == [0, 1] and not b.blocks[0]["targets"])
    if (a is None or issued(b, a) != i or only(b.peers(q["at"], LEND)) != i
            or q["store"]["projection"] or not (direct or b.scratch(target)) or only(b.defs[target]) != a
            or b.v[target]["ty"] != ("&" if shared else "&mut ") + f.ty
            or b.events[a]["successor"] is not None
            or not shared and (b.v[1]["immutable_ref"] or f.by_ref and f.immutable)):
        return
    if q["loan"] is not None:
        return a if reference(b, i) == a else None
    # A field borrowed immutably by the constructor can itself be a
    # shared reference even in a mutable or by-value environment.
    if (shared and (b.v[1]["immutable_ref"] or f.by_ref and f.immutable)
            and not any(item["at"] == q["at"] for item in b.raw["loans"])
            and tuple(q["at"]) in region_points(b.raw["inferred"].get(str(q["region"]), ""))):
        return a


def invoke(b, i, a):
    """A call on the captured closure itself, through the Fn or FnMut ABI."""
    u = sole(b, a, {"Move"})
    if u is None:
        return
    c = call(b, u)
    shared = b.events[i]["kind"] == "Shared"
    ty, function = ("Fn", "call") if shared else ("FnMut", "call_mut")
    e = b.events[u]
    if (not c or not c.written or c.written[-1] != "call" or c.site["macros"]
            or c.site["span"] != c.site["callsite"] or not b.events[a]["auto_ref"]
            or c.written[6:8] != tuple(b.site(i)["span"]) or c.args.get(1) != u
            or b.events[c.result]["callable"] != ty or c.block["callee"] != "std::ops::" + ty + "::" + function
            or not e["move_out"] or e["copy_type"] != shared or b.definition(u) != a
            or erased(e["type"]) != erased(b.events[a]["type"]) or not reaches_call(b, i, c)):
        return
    return c, [u, c.result]


def argument(b, i, a):
    """The original address is reborrowed as an actual call operand."""
    q = b.events[i]
    if q["kind"] == "Shared":
        link = child(b, i, a)
        if not link:
            return
        j, w = link
        u = move(b, w, "Call")
        if u is None or not b.events[w]["auto_ref"] or not (c := input_call(b, w, u)):
            return
        steps = [j, w, u]
    else:
        j = sole(b, a, {"Reservation"})
        if j is None or not (phase := reservation(b, j)) or not uninterrupted(b, phase):
            return
        c = phase.invoke
        steps = list(phase.cuts())
    if (c.written[-1] != "call" or c.block.get("method") or not reaches_call(b, i, c)
            or b.events[j]["place"] != dict(q["store"], projection=["deref"])
            or b.site(j)["span"] != b.site(i)["span"] or b.site(j)["macros"]
            or (end := retires(b, j, c)) is None or not continuous(b, j, end)):
        return
    return c, [*steps, end, c.result]


def starts(b, i, f, use, kind):
    for t in f.parent.participants[f.binding.local]:
        m = t.m
        if (not placed(b, t, f, [i]) or f.binding not in b.d.declared[m.handle]
                or not (name := column(f.parent, f.binding.local, m))
                or name != f.binding.name or use not in b.d.tokens[m.handle]
                or (f.binding.start, f.binding.stop) not in b.d.tokens[m.handle]):
            continue
        actor = "the captured " + name
        hit = t.match(quote(f"the {kind} borrow of {actor} starts here."),
                      quote(f"{actor} borrowed ({kind})."), context=inside)
        if agreement(t, hit) == "Inside the closure, ":
            yield t, actor, hit


def read(b, i, f, a, use, callable_value):
    kind = "immutable" if b.events[i]["kind"] == "Shared" else "mutable"
    data = invoke(b, i, a) if callable_value else argument(b, i, a)
    if callable_value and not data:
        return
    found = only(starts(b, i, f, use, kind))
    if not found:
        return
    t, actor, hit = found
    if not b.reasons[i]:
        why = "borrow of a captured callable" if callable_value else "address of a captured variable"
        b.record([i], [hit], why, via=[a, *(data[1] if callable_value else [])], capture=f.binding)
    if not data:
        return
    c, via = data
    n = retires(b, i, c)
    if (n is None or b.rows[n]["rule"] or b.reasons[n] or not continuous(b, i, n)
            or not placed(b, t, f, [n, c.result]) or outcomes(b, b.events[n]["at"][0])):
        return
    callee = actor if callable_value else c.function
    stem = f"the {kind} borrow of {actor} ends"
    end = t.match(quote(stem + " when " + callee + " returns."),
                  quote(stem + " on return from " + callee + "."), context=inside)
    if agreement(t, end) == "Inside the closure, ":
        why = "return of a captured callable" if callable_value else "captured address ends on return"
        b.record([n], [hit, end], why, via=[i, a, *via], capture=f.binding)


def run(b):
    if b.raw["kind"] != "Closure":
        return
    inner = [i for i in b.kind["Borrow"] if b.events[i]["place"]["local"] == 1 and not b.rows[i]["rule"]]
    if not inner:
        return
    for f in environment(b):
        for i in inner:
            if not (site := field_use(b, f, i)) or (a := stage(b, i, f)) is None:
                continue
            read(b, i, f, a, *site)
