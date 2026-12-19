"""Match a projected closure capture to one particular outer member."""
from rv3_arguments import sole
from rv3_borrows import erased, issue_store
from rv3_contact import access_name, column, field_at
from rv3_inventory import region_points
from rv3_link_captured import Field
from rv3_link_issuance import reference
from rv3_observe import only
from rv3_receipts import inputs
from rv3_transfers import noncopy


def projection(b, n, key, name):
    v = b.v[key.local]
    p = b.events[n]["place"]
    steps = p["projection"]
    if (p["local"] != key.local or not steps or steps[:-1] != ["deref"] * (len(steps) - 1)
            or not isinstance(steps[-1], dict) or "field" not in steps[-1]
            or b.events[n]["fields"] != [name]):
        return
    index = steps[-1]["field"]
    if len(steps) == 1:
        return field_at(b.d.members[key], (index,)) == name
    # A reference or a Box need not have the referent's field table
    # on its own declaration. Require independent corroboration of the
    # field number, in addition to the exact HIR access and MIR place.
    ty = v["ty"]
    for _ in steps[:-1]:
        if ty.startswith("&"):
            ty = ty[5:] if ty.startswith("&mut ") else ty[1:]
        elif ty.startswith("std::boxed::Box<") and ty.endswith(">"):
            ty = ty[len("std::boxed::Box<"):-1]
        else:
            return
    labels = {q["fields"][0] for j, q in enumerate(b.events)
              if j != n and q["place"] == p and len(q.get("fields", ())) == 1 and q["fields"][0]}
    if not labels:
        for raw in b.d.bodies.values():
            for q in raw["events"]:
                agg = q.get("aggregate")
                if (agg and agg["kind"] == "struct" and erased(q["type"]) == ty
                        and 0 <= index < len(agg["fields"])):
                    labels.add(agg["fields"][index])
    return labels == {name}


def expression(b, i, child, cell, key, name):
    x, y = b.site(i)["span"]
    uses = {u[:2] for u in b.d.hir["use"] if u[4:7] == (b.owner, key.start, key.stop)
            and u[-1] == key.name and x <= u[0] < u[1] <= y}
    if any(h[4] == b.owner and h[6:8] in uses and x <= h[0] < h[1] <= y
           and str(h[-1]) == name for h in b.d.hir["field"]):
        return True
    # A tuple scrutinee may consume all fields without writing ".0"
    # or ".1". Each matched field still has a use in the inner MIR.
    if not name.isdecimal() or len(uses) != 1 or not b.v[key.local]["ty"].startswith("("):
        return
    a, z = next(iter(uses))
    if not only(h for h in b.d.hir["match"] if x <= h[0] < a < z < h[1] <= y
                and b.d.source[h[0]:a].strip() == b"match" and b.d.source[z:h[1]].lstrip().startswith(b"{")):
        return
    path = cell["projection"]
    return any(e["place"]["local"] == 1 and e["place"]["projection"][:len(path)] == path and noncopy(e)
               for e in child["events"])


def borrowed(b, i, n):
    e = b.events[n]
    init = b.definition(n)
    if (init is None or e["k"] != "Move" or not e["move_out"] or e["fields"] or sole(b, init) != n
            or b.events[init]["type"] != e["type"] or b.site(init) != b.site(i)):
        return
    issue = only(b.peers(b.events[init]["at"], "Borrow"))
    if issue is None:
        return
    q = b.events[issue]
    shared = q["kind"] == "Shared"
    v = b.v[e["place"]["local"]]
    region = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    if (q["loan"] is None or issue_store(b, issue) != init or q["store"] != e["place"]
            or b.site(issue) != b.site(i) or not v["ref"] or v["ty"] != erased(e["type"])
            or v["immutable_ref"] != shared or v["copy_type"] != shared or e["copy_type"] != shared
            or tuple(q["at"]) not in region or tuple(b.events[i]["at"]) not in region):
        return
    if q["kind"] == "Mut { kind: ClosureCapture }":
        if not v["ty"].startswith("&mut "):
            return
    elif q["kind"] not in ("Shared", "Mut { kind: Default }") or reference(b, issue) != init:
        return
    return [issue, init, n]


def disjoint(b, i, child, pos, n):
    recv = child["vars"][1]
    if not recv["arg"] or b.site(n) != b.site(i):
        return
    field = (["deref"] if recv["ref"] else []) + [dict(field=pos)]
    debug = only(v for v in recv.get("names", ()) if v["place"]["local"] == 1
                 and v["place"]["projection"] in (field, field + ["deref"]))
    if not debug:
        return
    cell = debug["place"]
    by_ref = cell["projection"] != field
    e = b.events[n]
    if by_ref:
        steps = borrowed(b, i, n)
        if not steps:
            return
    elif noncopy(e) or e["k"] == "Copy" and e["copy_type"] and not e["move_out"]:
        steps = [n]
    else:
        return
    key = b.d.by_definition.get((b.body, *debug["source"]["callsite"]))
    name = only(b.events[steps[0]]["fields"])
    if (not key or not name or b.root(key.local) != key.name or b.v[key.local]["guard_ref"]
            or not (b.v[key.local]["user"] or b.v[key.local]["arg"])
            or debug["name"] != key.name + "__" + name
            or not projection(b, steps[0], key, name)
            or not expression(b, i, child, cell, key, name)):
        return
    ty = erased(e["type"])
    immutable = ty.startswith("&") and not ty.startswith("&mut ")
    if by_ref:
        ty = ty[1:] if immutable else ty.removeprefix("&mut ")
    return Field(b, i, n, key, cell, by_ref, False, immutable, ty), steps


def source(b, f, index, m, end=None):
    l = f.binding.local
    label = column(b, l, m, end, field=True)
    src = access_name(b, index, m, end)
    if not label or not src or "." not in src:
        return
    # A field can share a column with its parent only if it has
    # no column of its own for this binding.
    if label != src and (label != src.partition(".")[0] or any(
            key == f.binding and b.d.columns.get(h) == src for h, key in b.addressed.items())):
        return
    base, _, suffix = m.symbols[0].partition(".")
    if base.split("@")[0] == label.partition(".")[0] and suffix == label.partition(".")[2]:
        return src


def consequence_at_parent(b, f, dot, loss, src):
    l = f.binding.local
    if column(b, l, dot.m) != src.partition(".")[0]:
        return False
    if dot.words[0][loss[1][0]][1] != "All fields moved.":
        return True
    count = b.v[l].get("product_fields")
    moved = [b.events[q] for q in inputs(b, f.creation).values()
             if b.events[q]["place"]["local"] == l and noncopy(b.events[q])]
    return count and len(moved) == count and all(
        only(q for q in moved if q["place"]["projection"] == [dict(field=pos)]
             and q["fields"] == [field_at(b.d.members[f.binding], (pos,))])
        for pos in range(count))
