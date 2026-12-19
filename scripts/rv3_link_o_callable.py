"""The reference supplied to Fn or FnMut and loans ending on its return.

A call through a binding, a field or a reference has a receiver operand
and a tuple of arguments. The borrow of the callable, and the loans
stored inside its environment, have separate identities and captions.
"""
import re

from rv3_arguments import sole
from rv3_borrows import erased, issue_store, loan_key, mut_required
from rv3_boundaries import edges
from rv3_calls import call
from rv3_captures import closure_at, field_binding
from rv3_contact import access_name, column, field_at, on_site, qualifier
from rv3_inventory import region_points
from rv3_link_call_ends import continuous
from rv3_link_captured import capture
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import LEND, READS, only, quote
from rv3_paths import outcomes, written_row
from rv3_receipts import inputs


def boxed(b, i, a):
    """MIR writes an explicit object lifetime that the local's type elides."""
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    v = b.v[k]
    w = b.events[a]
    pat = r"std::boxed::Box<(dyn (?:for<[^>]+> )?std::ops::Fn\(.*\) -> .+)>"
    ty = re.fullmatch(pat, b.v[l]["ty"])
    if (not ty or q["place"]["projection"] or q["store"]["projection"] or not b.scratch(k)
            or not v["ref"] or not v["immutable_ref"] or not v["copy_type"] or w["successor"]
            or q["kind"] != "Shared" or q["loan"] is None or b.raw["loans"][q["loan"]].get("activate")
            or v["ty"] != "&" + b.v[l]["ty"]
            or erased(w["type"]) != "&std::boxed::Box<(" + ty[1] + " + '_)>"):
        return False
    return tuple(q["at"]) in region_points(b.raw["indexed"].get(str(q["region"]), ""))


def invocation(b, site):
    """Require the HIR application and both ABI arguments of this call."""
    op = b.events[site]
    trait = op["callable"]
    if trait not in ("Fn", "FnMut") or op["arity"] != 2:
        return
    c = call(b, site)
    callee = "std::ops::Fn::call" if trait == "Fn" else "std::ops::FnMut::call_mut"
    if (not c or c.result != site or not c.written or c.written[-1] != "call"
            or c.block["callee"] != callee or c.block["call_source"] != "Normal"
            or not c.block["real"] or c.block["cleanup"] or c.site["macros"] or c.site["lowering"]
            or c.site["span"] != c.site["callsite"] or set(c.args) != {1, 2}
            or edges(b, op["at"]) != [tuple(op["successor"])] or contrary(b, site)):
        return
    first, second = c.args[1], c.args[2]
    a, pack = b.definition(first), b.definition(second)
    if a is None or pack is None or sole(b, a) != first or sole(b, pack) != second:
        return
    for arg, src in ((first, a), (second, pack)):
        v = b.events[arg]
        if (v["k"] != "Move" or v["place"] != b.events[src]["place"]
                or v["type"] != b.events[src]["type"] or v["op"] != "Call"):
            return
    agg = b.events[pack].get("aggregate")
    args = inputs(b, pack)
    if (not agg or agg["kind"] != "tuple" or agg["arity"] != c.written[10] or args is None
            or b.site(pack)["span"] != c.site["span"] or not all(c.argument(j) for j in range(agg["arity"]))):
        return
    i = only(b.peers(b.events[a]["at"], LEND))
    if i is None:
        return
    q = b.events[i]
    src = b.site(i)
    if (q["k"] != "Borrow" or q["kind"] != ("Shared" if trait == "Fn" else "Mut { kind: Default }")
            or not b.events[a]["auto_ref"] or issue_store(b, i) != a
            or reference(b, i) != a and not boxed(b, i, a)
            or src["macros"] or src["lowering"] or src["callsite"] != src["span"]
            or src["span"] != c.block["arguments"][0]["span"] or tuple(src["span"]) != c.written[6:8]
            or b.events[first]["copy_type"] != (trait == "Fn") or trait == "FnMut" and not b.events[first]["move_out"]
            or written_row(b, i) != written_row(b, site)):
        return
    return i, [i, a, first, pack, second, site]


def unique(b, n):
    e = b.events[n]
    return not any(j != n and b.events[j]["place"] == e["place"] and written_row(b, j) == written_row(b, n)
                   for j in b.kind[e["k"]])


def dot(b, n, t, role):
    l = b.events[n]["place"]["local"]
    m = t.m
    return (m.role == role and m.line == m.end and on_site(b, n, m) and b.d.on_branch(m)
            and m.endpoints == (m.handle, None) and binding(b, m.binding, l)
            and column(b, l, m, field=True) == m.column and m.symbols[0].partition("@")[0] == m.column
            and b.d.stroke_lanes.get(m.id, m.lane) == m.lane)


def receiver(b, i, t, role):
    """The call target use resolves to this actual value, even for (task.run)()."""
    q = b.events[i]
    p = q["place"]
    l = p["local"]
    if not dot(b, i, t, role):
        return
    m = t.m
    key = m.binding
    name = access_name(b, i, m)
    x, y = b.site(i)["span"]
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and x <= u[0] < u[1] <= y)
    if not name or not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name:
        return
    tokens = b.d.tokens[m.handle]
    path = p["projection"]
    st = b.v[q["store"]["local"]]["ty"]
    if path in ([], ["deref"]):
        if (use[:2] != (x, y) or q["fields"] or m.column != name.lstrip("*")
                or use[:2] not in tokens and (key.start, key.stop) not in tokens):
            return
        ty = b.v[l]["ty"]
        if path:
            if not b.v[l]["immutable_ref"] or not ty.startswith("&"):
                return
            ty = ty[1:]
        if st != ("&" if q["kind"] == "Shared" else "&mut ") + ty:
            return
    else:
        step = only(path)
        if not step or "field" not in step:
            return
        f = field_at(b.d.members[key], (step["field"],))
        if (not f or q["fields"] != [f] or name != m.column
                or not only((s, z) for s, z in tokens if use[1] < s < z <= y
                            and b.d.source[s:z].decode() == f)
                or not only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == (x, y)
                            and h[6:8] == use[:2] and h[-1] == f)):
            return
    return name


def read(b, n, t, full, short):
    hit = t.match(full, short, context=qualifier(b, n))
    head = agreement(t, hit)
    if (head not in (None, "On this path, ") and (head or t.m.lane or not outcomes(b, b.events[n]["at"][0]))):
        return hit


def start(b, site, i):
    q = b.events[i]
    p = q["place"]
    trait = b.events[site]["callable"]
    shared = trait == "Fn"
    kind = "immutable" if shared else "mutable"
    noun = "an immutable" if shared else "a mutable"
    field = p["projection"] and p["projection"] != ["deref"]
    for t in b.participants[p["local"]]:
        name = receiver(b, i, t, "call")
        if not name:
            continue
        if field:
            why = "requires mut on " + t.m.binding.name if not shared and mut_required(b, t.m, p) else ""
            full = "call takes " + noun + " reference to the closure in " + name
            short = name + " borrowed for the call (" + kind
            if why:
                full += " (" + why + ")"
                short += ", " + why
        else:
            full = trait + " call takes " + noun + " reference to " + name
            short = name + " borrowed for the " + trait + " call (" + kind
        hit = read(b, i, t, "[Tt]he " + quote(full + "."), quote(short + ")."))
        if hit:
            yield hit


def returning(b, site, n, t, kind, lender, target):
    e = b.events[n]
    if (not dot(b, n, t, "dot") or b.events[site]["successor"] != e["successor"]
            or e["at"] != b.events[site]["at"] or not unique(b, n)):
        return
    stem = "[Tt]he " + quote(kind + " borrow of " + lender + " ends ")
    return read(b, n, t, stem + quote("when " + target + " returns."),
                stem + quote("on return from " + target + "."))


def receiver_end(b, site, i, n):
    q = b.events[i]
    kind = "immutable" if q["kind"] == "Shared" else "mutable"
    if q["place"]["projection"] == ["deref"] or not continuous(b, i, n):
        return
    for t in b.participants[q["place"]["local"]]:
        name = receiver(b, i, t, "dot")
        if name and (hit := returning(b, site, n, t, kind, name, name)):
            yield hit


def environment(b, site, i, n):
    """Follow the exact captured local and environment field to this invocation."""
    q, e = b.events[i], b.events[n]
    p = q["place"]
    l = p["local"]
    if p["projection"] or e["loan"] is None:
        return
    make = only(j for j in b.defs[l] if b.events[j]["place"] == p and closure_at(b.events[j]))
    if make is None or not b.reaches(make, i):
        return
    agg = b.events[make]
    owner = closure_at(agg)
    inner = b.d.bodies.get(owner)
    x, y = b.site(make)["span"]
    if (not inner or inner["kind"] != "Closure" or not inner["vars"][1]["arg"]
            or b.site(make)["macros"] or not only(h for h in b.d.hir["closure"] if x <= h[0] < h[1] <= y)
            or not x <= inner["source"]["span"][0] < inner["source"]["span"][1] <= y
            or erased(agg["type"]) != b.v[l]["ty"]
            or inner["vars"][1]["ty"] != b.v[q["store"]["local"]]["ty"]):
        return
    fields = inputs(b, make)
    if not fields or len(fields) != agg["aggregate"]["arity"]:
        return
    key = only(j for j in b.kind["Borrow"] if loan_key(b.events[j]) == loan_key(e))
    if key is None or not continuous(b, key, n):
        return
    a = issue_store(b, key)
    operand = sole(b, a, READS) if a is not None else None
    if operand is None or operand not in fields.values():
        return
    slot = b.events[operand]["ordinal"]
    ident = field_binding(b.d, inner, slot, b.body)
    cap = ident and capture(b, make, operand, ident, creation=True)
    src = b.events[key]
    if (not cap or not cap.by_ref or cap.binding.local != src["place"]["local"]
            or b.definition(operand) != a or fields.get(slot) != operand):
        return
    if b.root(l):
        target = only(name for t in b.participants[l] if (name := receiver(b, i, t, "dot")))
    elif b.scratch(l) and b.site(make)["span"] == b.site(i)["span"]:
        target = "the closure"
    else:
        return
    if not target:
        return
    kind = {"Shared": "immutable", "Mut { kind: ClosureCapture }": "unique",
            "Mut { kind: Default }": "mutable"}.get(src["kind"])
    if not kind:
        return
    for t in b.participants[cap.binding.local]:
        if t.m.binding != cap.binding or t.m.column != cap.binding.name:
            continue
        lender = ("*" if cap.through else "") + t.m.column
        if hit := returning(b, site, n, t, kind, lender, target):
            yield hit, [key, a, operand, make]


def run(b):
    for site in b.kind["CallResult"]:
        rc = invocation(b, site)
        if not rc:
            continue
        i, via = rc
        if not b.reasons[i] and not b.rows[i]["rule"] and unique(b, i):
            if hit := only(start(b, site, i)):
                b.record([i], [hit], "reference supplied to callable", via=via[1:])
        for n in b.peers(b.events[site]["at"], "LoanEnd"):
            if b.reasons[n] or b.rows[n]["rule"]:
                continue
            if loan_key(b.events[n]) == loan_key(b.events[i]):
                if hit := only(receiver_end(b, site, i, n)):
                    b.record([n], [hit], "callable receiver loan ends", via=via)
            elif data := only(environment(b, site, i, n)):
                hit, cap = data
                b.record([n], [hit], "captured loan ends on invocation return", via=[*via, *cap])
