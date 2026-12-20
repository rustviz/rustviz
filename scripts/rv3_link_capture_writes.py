"""An inner store displayed at a captured binding's outer column.

Resolve the destination twice, from the operand building the closure
and from the debug projection of its receiver. In particular, a borrow
of *p and a borrow of p occupy different places in the environment.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issue_store
from rv3_captures import inside
from rv3_contact import access_name, field_at
from rv3_inventory import region_points
from rv3_link_captured import capture, construction
from rv3_link_updates import dot, update
from rv3_observe import only, quote
from rv3_transfers import noncopy
from rv3_writes import written


def destination(b, i):
    w = b.events[i]
    s = b.site(i)
    op = written(b, i)
    if (w["place"]["local"] != 1 or w["op"] != "Use" or w["successor"] is not None
            or w["repr"]["glue"] or w["unsize_slice"] or not op or op[2] != op[3]
            or s["macros"] or not s["callsite"] == s["span"] == list(op[:2])):
        return
    if op[-1] == "update":
        proved = update(b, i)
        if proved:
            return proved[:2]
        return
    refs = list(b.peers(w["at"], "ReferentWrite"))
    if b.v[1]["ref"]:
        if (len(refs) != 1 or b.events[refs[0]]["place"] != w["place"]
                or b.events[refs[0]]["successor"] is not None or b.site(refs[0]) != s):
            return
    elif refs:
        return
    return op, [i, *refs]


def origin(a, ctor, n, key, debug, borrowed):
    arg = a.events[n]
    if not borrowed:
        if capture(a, ctor, n, (key, debug["place"], False), creation=True):
            return n, [], a.v[key.local]["ty"]
        return
    j = a.definition(n)
    if (not noncopy(arg) or j is None or sole(a, j) != n or a.events[j]["type"] != arg["type"]
            or a.site(j)["span"] != a.site(ctor)["span"]):
        return
    k = only(a.peers(a.events[j]["at"], "Borrow"))
    if k is None:
        return
    q, slot = a.events[k], a.v[arg["place"]["local"]]
    points = region_points(a.raw["indexed"].get(str(q["region"]), ""))
    if (q["place"]["local"] != key.local or q["loan"] is None or issue_store(a, k) != j
            or q["kind"] not in ("Mut { kind: ClosureCapture }", "Mut { kind: Default }")
            or not slot["ref"] or slot["immutable_ref"] or slot["ty"] != erased(arg["type"])
            or not slot["ty"].startswith("&mut ") or tuple(q["at"]) not in points
            or tuple(a.events[ctor]["at"]) not in points):
        return
    path = q["place"]["projection"]
    v = a.v[key.local]
    ty = v["ty"]
    if path[:1] == ["deref"]:
        if not v["ref"] or v["immutable_ref"] or not ty.startswith("&mut "):
            return
        ty, path = ty[5:], path[1:]
    if path:
        if (len(path) != 1 or not isinstance(path[0], dict) or "field" not in path[0]
                or not only(q["fields"])):
            return
        if a.d.members[key] and field_at(a.d.members[key], (path[0]["field"],)) != q["fields"][0]:
            return
    elif ty != slot["ty"][5:] or q["fields"]:
        return
    return k, q["fields"], slot["ty"][5:]


def resolve(b, i, op, built):
    a, ctor, operands = built
    w, recv = b.events[i], b.v[1]
    path = w["place"]["projection"]
    start = ["deref"] if recv["ref"] else []
    pos = len(start)
    if len(path) <= pos or path[:pos] != start or not isinstance(path[pos], dict):
        return
    n = operands.get(path[pos].get("field"))
    if n is None:
        return
    base = path[:pos+1]
    debug = only(x for x in recv.get("names", ()) if x["place"]["local"] == 1
                 and x["place"]["projection"] in (base, base + ["deref"]))
    if not debug or debug["source"]["span"] != debug["source"]["callsite"]:
        return
    prefix = debug["place"]["projection"]
    borrowed = prefix != base
    key = b.d.by_definition.get((a.body, *debug["source"]["callsite"]))
    if not key or path[:len(prefix)] != prefix or a.root(key.local) != key.name:
        return
    from_outer = origin(a, ctor, n, key, debug, borrowed)
    if not from_outer:
        return
    k, fields, ty = from_outer
    if debug["name"] != "__".join([key.name, *fields]):
        return
    suffix = path[len(prefix):]
    member = None
    if len(suffix) == 2 and isinstance(suffix[0], dict) and not fields and borrowed:
        member = field_at(a.d.members[key], (suffix[0].get("field"),))
        if not member or suffix[1] != "deref" or w["fields"] != [None, member]:
            return
    elif (suffix not in ([], ["deref"]) or w["fields"] != [None]
          or ty != ("&mut " if suffix else "") + erased(w["type"])):
        return
    p = a.events[k]["place"]["projection"]
    star = bool(suffix) or p == ["deref"]
    names = [key.name, *fields] + ([member] if member else [])
    lhs = ("*" if star else "") + ".".join(names)
    lo, hi = op[6:8]
    root = lo + int(star)
    end = root + len(key.name.encode())
    if (b.d.source[lo:hi].decode() != lhs or not only(
            r for r in b.d.hir["use"] if r[:2] == (root, end) and r[4] == a.body
            and r[5:7] == (key.start, key.stop) and r[-1] == key.name)):
        return
    if len(names) > 1 and not only(
            r for r in b.d.hir["field"] if r[:2] == (root, hi) and r[4] == a.body
            and r[6:8] == (root, end) and r[-1] == names[-1]):
        return
    # The resolved base carries both identifiers, including when the
    # displayed field has its own column under that base.
    if not only(h for h, bind in b.d.chosen.items() if bind == key
                and b.d.columns.get(h) == key.name
                and {(key.start, key.stop), (root, end)} <= b.d.tokens.get(h, set())):
        return
    return key, k, borrowed, bool(suffix), member


def capture_writes(b):
    if b.raw["kind"] != "Closure" or b.v[1]["immutable_ref"]:
        return
    writes = [(i, dest) for i in b.kind["Assignment"] if (dest := destination(b, i))]
    if not writes or not (built := construction(b)):
        return
    for i, (op, ids) in writes:
        proof = resolve(b, i, op, built)
        if not proof:
            continue
        key, k, borrowed, behind, member = proof
        for t in b.target:
            m = t.m
            if (m.binding != key or m.lane or b.d.chosen.get(m.handle) != key
                    or not dot(b, i, m)):
                continue
            expr = access_name(built[0], k, m)
            if not expr or expr.lstrip("*") != m.column:
                continue
            if b.v[1]["ref"] and borrowed and not behind:
                explain = f"the FnMut closure writes to {expr} through its captured mutable reference."
                brief = f"{expr} is written through the FnMut closure’s mutable capture."
            else:
                what = "the captured " + expr
                if member:
                    what = f"field {member} of {what}"
                if behind:
                    what = "the value behind " + what
                explain = f"this assignment writes a new value to {what}."
                brief = f"{what} is written here."
            if hit := t.match(quote(explain), quote(brief), context=inside):
                if op[-1] == "update":
                    store, operand, *refs = ids
                    b.record([store, *refs], [hit], "write through closure field", capture=key, via=[operand])
                else:
                    b.record(ids, [hit], "write through closure field", capture=key)
