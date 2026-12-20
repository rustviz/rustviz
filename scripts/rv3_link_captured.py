"""Read calls on closure environment fields at their outer columns.

Join the outer aggregate operand to the hidden receiver's debug place,
including the distinction between capturing *r and capturing r by value
and later borrowing through it. Only the explicitly scoped inner clauses
can witness instructions of this body.
"""
from dataclasses import dataclass

from rv3_arguments import sole
from rv3_borrows import erased, issue_store, issued
from rv3_captures import closure_at, field_binding, inside
from rv3_contact import column, on_site, resolved_use
from rv3_departures import routes
from rv3_inventory import region_points
from rv3_link_address import reaches_call
from rv3_link_issuance import reference
from rv3_link_phases import input_call, reservation, uninterrupted
from rv3_link_shared import retires
from rv3_observe import Body, LEND, only, quote
from rv3_receipts import inputs
from rv3_transfers import noncopy


@dataclass
class Field:
    parent: Body
    creation: int
    operand: int
    binding: object
    place: dict
    by_ref: bool
    through: bool
    immutable: bool
    ty: str


def construction(b):
    if b.raw["kind"] != "Closure" or not b.v[1]["arg"]:
        return
    creator = only((parent, e) for parent, raw in b.d.bodies.items()
                   for e in raw["events"] if closure_at(e) == b.body)
    if not creator or creator[0] != b.owner:
        return
    parent, op = creator
    recv = b.v[1]
    prefix = ("&" if recv["immutable_ref"] else "&mut ") if recv["ref"] else ""
    if op["place"]["projection"] or recv["ty"] != prefix + erased(op["type"]):
        return
    outer = Body(b.d, b.d.bodies[parent], b.target)
    i = only(j for j in outer.peers(op["at"], "Assignment") if outer.events[j] == op)
    if i is None or outer.site(i)["macros"]:
        return
    x, y = outer.site(i)["span"]
    if (not only(r for r in b.d.hir["closure"] if r[:2] == (x, y))
            or not x == b.raw["source"]["span"][0] < b.raw["source"]["span"][1] <= y):
        return
    operands = inputs(outer, i)
    if not operands or len(operands) != op["aggregate"]["arity"]:
        return
    return outer, i, operands


def environment(b):
    built = construction(b)
    if not built:
        return
    outer, i, operands = built
    for idx, n in operands.items():
        key = field_binding(b.d, b.raw, idx, outer.body)
        if key and (field := capture(outer, i, n, key)):
            yield field


def capture(outer, i, n, key, *, creation=False):
    bind, place, by_ref = key
    arg = outer.events[n]
    local = bind.local
    v = outer.v[local]
    if (not v["user"] and not v["arg"] or outer.root(local) != bind.name
            or arg["k"] not in ("Move", "Copy") or arg["k"] == "Move" and not arg["move_out"]):
        return
    if not by_ref:
        if (arg["place"] == dict(local=local, projection=[]) and erased(arg["type"]) == v["ty"]
                and arg["copy_type"] == v["copy_type"] and (arg["copy_type"] or noncopy(arg))):
            return Field(outer, i, n, bind, place, False, False, v["immutable_ref"], v["ty"])
        return
    stage = outer.definition(n)
    if (stage is None or sole(outer, stage) != n or outer.site(stage)["span"] != outer.site(i)["span"]
            or outer.events[stage]["type"] != arg["type"]):
        return
    issue = only(outer.peers(outer.events[stage]["at"], LEND))
    if issue is None:
        return
    q = outer.events[issue]
    src = q["place"]
    through = src["projection"] == ["deref"]
    if src["local"] != local or src["projection"] and not through:
        return
    ty = v["ty"]
    if through:
        if v["ref"] and ty.startswith("&"):
            ty = ty[1:] if v["immutable_ref"] else ty.removeprefix("&mut ")
        elif (creation and ty.startswith("std::boxed::Box<") and ty.endswith(">")
              and q["kind"] == "Shared" and q["loan"] is not None):
            ty = ty[len("std::boxed::Box<"):-1]
        else:
            return
    shared = q["kind"] == "Shared"
    slot = outer.v[arg["place"]["local"]]
    regions = outer.raw["inferred" if q["loan"] is None else "indexed"]
    if (erased(arg["type"]) != ("&" if shared else "&mut ") + ty or shared != arg["copy_type"]
            or not slot["ref"] or slot["ty"] != erased(arg["type"]) or slot["immutable_ref"] != shared
            or tuple(outer.events[i]["at"]) not in region_points(regions.get(str(q["region"]), ""))):
        return
    if q["kind"] == "Mut { kind: ClosureCapture }":
        # A unique capture can borrow r itself, or *r. The former
        # cannot witness a later operation on its pointee.
        if (not through and not creation or v["immutable_ref"] or q["loan"] is None
                or issue_store(outer, issue) != stage
                or tuple(q["at"]) not in region_points(outer.raw["indexed"].get(str(q["region"]), ""))):
            return
    elif q["k"] != "Borrow" or reference(outer, issue) != stage:
        return
    return Field(outer, i, n, bind, place, True, through, shared, ty)


def receiver(b, field, i):
    if resolved_use(field.parent, field.binding.local, b.site(i)["span"], True):
        return method(b, field, i)


def method(b, field, i):
    """Caller must resolve the complete receiver expression in the outer body."""
    e = b.events[i]
    mutable = e["k"] == "Reservation"
    if mutable and (b.v[1]["immutable_ref"] or field.by_ref and field.immutable):
        return
    ty = field.ty
    behind = e["place"] != field.place
    if behind:
        if (field.by_ref or not ty.startswith("&") or mutable and field.immutable
                or e["place"] != dict(local=1, projection=field.place["projection"] + ["deref"])):
            return
        ty = ty[1:] if field.immutable else ty.removeprefix("&mut ")
    if b.v[e["store"]["local"]]["ty"] != ("&mut " if mutable else "&") + ty:
        return
    if mutable:
        ph = reservation(b, i)
        if not ph or ph.end is None or not uninterrupted(b, ph):
            return
        c = ph.invoke
        indices = (*ph.cuts(), ph.end)
    else:
        if e["kind"] != "Shared":
            return
        stage = reference(b, i)
        # FnOnce can own an immutable reference. Its field reborrow
        # needs no BorrowIndex, even though the receiver is by value.
        if stage is None and e["loan"] is None and field.immutable and (field.by_ref or behind):
            stage = issue_store(b, i)
            if (stage is None or issued(b, stage) != i or e["store"]["projection"]
                    or only(b.peers(e["at"], LEND)) != i
                    or any(q["at"] == e["at"] for q in b.raw["loans"])
                    or tuple(e["at"]) not in region_points(b.raw["inferred"].get(str(e["region"]), ""))):
                return
        if stage is None or not b.events[stage]["auto_ref"]:
            return
        n = sole(b, stage, {"Move"})
        if n is None or not b.events[n]["copy_type"] or not b.events[n]["move_out"]:
            return
        c = input_call(b, stage, n)
        if not c or c.args.get(1) != n or not reaches_call(b, i, c):
            return
        end = retires(b, i, c)
        if end is None:
            return
        indices = i, stage, n, end
    if not c.block.get("method") or c.written[-1] != "method" or c.target() != c.function:
        return
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    if tuple(c.block["end"]) not in region_points(regions.get(str(e["region"]), "")):
        return
    outer = field.parent
    start, stop = outer.site(field.creation)["span"]
    if (not start < c.written[0] < c.written[1] <= stop
            or any(owner == b.owner and start < r[0] <= c.written[0] < c.written[1] <= r[1] <= stop
                   for (owner, _), r in b.d.legs.items())):
        return
    return c, indices, behind


def creation_lane(field, m):
    """The outer branch stroke must still be present on a captured dot."""
    a = field.parent
    origin = a.site(field.creation)["span"]
    scope = routes(a.d, a.raw)
    lanes = {s.lane for s, _ in a.d.strokes if s.handle == m.handle and s.lane
             and s.role == "branch_line" and s.line <= m.line <= s.end and scope.lane(s, origin)}
    return lanes == ({m.lane} if m.lane else set()) and scope.lane(m, origin)


def calls(b, field, i):
    info = receiver(b, field, i)
    if not info:
        return
    c, indices, behind = info
    for t in field.parent.participants[field.binding.local]:
        m = t.m
        if (m.role != "dot" or m.binding != field.binding or m.endpoints != (m.handle, None)
                or m.lane or m.end != m.line or not all(on_site(b, k, m) for k in indices)
                or not creation_lane(field, m)
                or b.d.chosen.get(m.handle) != field.binding
                or tuple(b.site(i)["span"]) not in b.d.tokens[m.handle]
                or (field.binding.start, field.binding.stop) not in b.d.tokens[m.handle]):
            continue
        name = column(field.parent, field.binding.local, m)
        if not name:
            continue
        # The same spelling in two closure bodies on one row could
        # otherwise select the same physical caption in both ledgers.
        if only(r for r in b.d.hir["application"] if r[4] == b.owner and r[8] == m.line
                and r[-1] == "method" and b.d.source[r[6]:r[7]].decode() == c.function) != c.written:
            continue
        actor = "the captured " + ("*" if field.through else "") + name
        if behind:
            actor = "the value behind " + actor
        for fn in c.names():
            if fn != c.function and list(c.argument(1)[:2]) != c.block["arguments"][1]["span"]:
                continue
            if b.events[i]["k"] == "Reservation":
                terms = [f"{fn} borrows {actor} mutably until the call returns."]
                short = [f"mutable borrow of {actor} for {fn} until return."]
            else:
                end = "the immutable borrow of " + actor + " ends"
                terms = [f"{fn} borrows {actor} immutably.", f"{end} when {fn} returns."]
                short = [f"immutable borrow of {actor} for {fn}.", f"{end} on return from {fn}."]
            hit = t.match(list(map(quote, terms)), list(map(quote, short)), context=inside)
            if hit:
                b.record(indices, [hit], "method borrow of exact closure field", via=[c.result],
                         capture=field.binding)
                return


def captured(b):
    if b.raw["kind"] != "Closure":
        return
    candidates = [k for k in b.kind["Reservation"] + b.kind["Borrow"]
                  if b.events[k]["place"]["local"] == 1 and not b.rows[k]["rule"] and not b.reasons[k]]
    if candidates:
        for field in environment(b):
            for i in candidates:
                calls(b, field, i)
