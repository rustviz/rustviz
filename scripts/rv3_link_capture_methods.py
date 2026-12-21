"""Calls on a captured field, including closures created on a branch.

The method, environment field and source-level projection must agree.
The outer lane locates the closure's creation, while the call itself
belongs to the inner body. Check them separately.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_captures import inside
from rv3_contact import column, field_at, resolved_use
from rv3_link_branch_products import live
from rv3_link_captured import Field, capture, construction, creation_lane, method
from rv3_link_issuance import reference
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import noncopy


def projected(a, ctor, n, key, debug, borrowed):
    e = a.events[n]
    k = n
    ty = erased(e["type"])
    shared = False
    if borrowed:
        w = a.definition(n)
        if (w is None or sole(a, w) != n or e["k"] != "Move" or not e["move_out"]
                or e["type"] != a.events[w]["type"] or a.site(w)["span"] != a.site(ctor)["span"]):
            return
        k = only(a.peers(a.events[w]["at"], "Borrow"))
        if k is None or reference(a, k) != w or not live(a, k, ctor):
            return
        shared = a.events[k]["kind"] == "Shared"
        ref = "&" if shared else "&mut "
        if e["copy_type"] != shared or not ty.startswith(ref):
            return
        ty = ty[len(ref):]
    elif not noncopy(e) and not (e["k"] == "Copy" and e["copy_type"] and not e["move_out"]):
        return
    q = a.events[k]
    path = q["place"]["projection"]
    if (q["place"]["local"] != key.local or len(path) != 1 or not isinstance(path[0], dict)
            or "field" not in path[0]):
        return
    name = field_at(a.d.members[key], (path[0]["field"],))
    if (not name or q["fields"] != [name] or debug["name"] != key.name + "__" + name):
        return
    if not borrowed and ty.startswith("&"):
        shared = not ty.startswith("&mut ")
    return Field(a, ctor, n, key, debug["place"], borrowed, False, shared, ty), name


def resolve(b, i, built):
    a, ctor, operands = built
    q = b.events[i]
    start = ["deref"] if b.v[1]["ref"] else []
    proj = q["place"]["projection"]
    j = len(start)
    if (proj[:j] != start or len(proj) <= j or not isinstance(proj[j], dict)
            or q["fields"] != [None] or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]):
        return
    idx = proj[j].get("field")
    n = operands.get(idx)
    prefix = start + [dict(field=idx)]
    if n is None or a.events[n]["ordinal"] != idx or a.site(n) != a.site(ctor):
        return
    debug = only(r for r in b.v[1]["names"] if r["place"]["local"] == 1
                 and r["place"]["projection"] in (prefix, prefix + ["deref"]))
    if (not debug or debug["source"]["macros"] or debug["source"]["span"] != debug["source"]["callsite"]):
        return
    key = b.d.by_definition.get((a.body, *debug["source"]["span"]))
    if not key or a.root(key.local) != key.name:
        return
    borrowed = debug["place"]["projection"] != prefix
    if debug["name"] == key.name:
        f = capture(a, ctor, n, (key, debug["place"], borrowed))
        member = None
    else:
        info = projected(a, ctor, n, key, debug, borrowed)
        if not info:
            return
        f, member = info
    if not f:
        return
    info = method(b, f, i)
    if not info:
        return
    c, ids, behind = info
    span = tuple(b.site(i)["span"])
    use = only(h for h in b.d.hir["use"] if h[4] == a.body and span[0] <= h[0] < h[1] <= span[1])
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or not resolved_use(a, key.local, list(use[:2]), True)
            or not only(h for h, k in b.d.chosen.items() if k == key and b.d.columns[h] == key.name
                        and use[5:7] in b.d.tokens.get(h, set()))):
        return
    if member:
        if not only(h for h in b.d.hir["field"] if h[4] == a.body and h[:2] == span
                    and h[6:8] == use[:2] and str(h[-1]) == member):
            return
    elif use[:2] != span:
        return
    # Resolve a repeated method name by its complete receiver. The same
    # receiver and method on this row cannot be assigned by occurrence order.
    arg = c.argument(0)
    if (not arg or arg[:2] != span or arg[2] != arg[3] or c.written[8] != arg[2]
            or only(h for h in b.d.hir["application"] if h[4] == a.body and h[8] == arg[2]
                    and h[-1] == "method" and b.d.source[h[6]:h[7]].decode() == c.function
                    and any(r[4:6] == h[4:6] and r[6] == 0 and b.d.source[r[0]:r[1]] == b.d.source[slice(*span)]
                            for r in b.d.hir["argument"])) != c.written):
        return
    return f, member, c, ids, behind


def placed(b, t, f, ids):
    m = t.m
    if (m.role != "dot" or m.binding != f.binding or m.endpoints != (m.handle, None)
            or m.line != m.end or b.d.chosen.get(m.handle) != f.binding
            or any(written_row(b, n) != m.line for n in ids)):
        return False
    return creation_lane(f, m)


def proof(b, i, f, member, c, ids, behind):
    for t in f.parent.participants[f.binding.local]:
        m = t.m
        if not placed(b, t, f, ids):
            continue
        name = column(f.parent, f.binding.local, m, field=True)
        if (not name or name != f.binding.name + ("." + member if member else "")
                or tuple(b.site(i)["span"]) not in b.d.tokens.get(m.handle, set())):
            continue
        actor = "the captured " + ("*" if f.through else "") + name
        if behind:
            actor = "the value behind " + actor
        fn = c.function
        if b.events[i]["k"] == "Reservation":
            ex = [f"{fn} borrows {actor} mutably until the call returns."]
            br = [f"mutable borrow of {actor} for {fn} until return."]
        else:
            end = "the immutable borrow of " + actor + " ends"
            ex = [f"{fn} borrows {actor} immutably.", f"{end} when {fn} returns."]
            br = [f"immutable borrow of {actor} for {fn}.", f"{end} on return from {fn}."]
        hit = t.match(list(map(quote, ex)), list(map(quote, br)), context=inside)
        if agreement(t, hit) == "Inside the closure, ":
            yield hit


def capture_methods(b):
    if b.raw["kind"] != "Closure" or not (built := construction(b)):
        return
    for i in b.kind["Reservation"] + b.kind["Borrow"]:
        if b.events[i]["place"]["local"] != 1:
            continue
        result = resolve(b, i, built)
        if not result:
            continue
        f, member, c, ids, behind = result
        # The issue and the end are proof premises for an immutable call.
        # Leave both of those events to the loan readers.
        keys = [n for n in ids if b.events[n]["k"] not in ("Borrow", "LoanEnd")
                and not b.rows[n]["rule"] and not b.reasons[n]]
        hit = keys and only(proof(b, i, *result))
        if hit:
            b.record(keys, [hit], "method on a resolved closure capture", capture=f.binding,
                     via=[c.result, *(n for n in ids if n not in keys)])
