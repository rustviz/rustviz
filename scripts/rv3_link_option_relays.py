"""An Option<&T> goes from first or last into unwrap's receiver slot.

Resolve the slice conversion and method, the entire HIR operand and
the matching arrow. A direct result and a reborrow have different
captions and different destinations.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call, logo
from rv3_contact import on_site
from rv3_link_branch_products import condition
from rv3_link_call_refs import endpoint, returned, transfer
from rv3_link_deref import consumer, conversion
from rv3_link_index_receivers import same_loan
from rv3_link_method_relays import single
from rv3_link_nested import argument
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import check_path


def chain(b, z):
    q = conversion(b, z)
    if (not q or q.mutable or q.adjustment or not q.target.startswith("[")
            or not same_loan(b, b.events[q.first])):
        return
    use = consumer(b, q)
    if not use:
        return
    c, pos, steps = use
    i = c.result
    if (c.function not in ("first", "last") or pos != 1 or not single(b, c)
            or c.written[-1] != "method" or not c.block.get("method")
            or c.block["callee"] != "core::slice::<impl [T]>::" + c.function or len(c.args) != 1
            or c.site["span"] != b.site(z)["span"] or not c.argument(0)
            or not list(c.argument(0)[:2]) == b.site(q.first)["span"] == c.block["arguments"][0]["span"]
            or not same_loan(b, b.events[steps[0]])):
        return
    n = sole(b, i, {"Move"})
    if n is None or not path_to(b, i, n) or b.definition(n) != i:
        return
    e, read = b.events[i], b.events[n]
    ty = q.target[1:-1]
    if (not read["copy_type"] or not read["move_out"] or read["ordinal"] != 1
            or not read["type"] == e["type"] or read["place"] != e["place"]
            or not b.v[e["place"]["local"]]["copy_type"] or e["place"]["projection"]
            or erased(e["type"]) != "std::option::Option<&"+ty+">"
            or b.pred.get(tuple(e["successor"])) != {tuple(e["at"])}):
        return
    outer = call(b, n)
    if not outer or outer.args != {1: n} or outer.block["arguments"] != [c.site]:
        return
    j = outer.result
    if (not single(b, outer) or not outer.argument(0) or outer.argument(0)[:5] != c.written[:5]
            or outer.written[-1] != "method" or not outer.block.get("method")
            or outer.function != "unwrap" or argument(b, outer, i, n) != (c.function, "unwrap")
            or outer.block["callee"] != "std::option::Option::<T>::unwrap"
            or erased(b.events[j]["type"]) != "&"+ty):
        return
    return q, c, outer, n, [*q.steps(), *steps]


def arrows(b, c, outer, n):
    line = b.lines[c.written[2]]
    t = only(t for t in line if logo(outer, t.m))
    if (not t or t.m.binding or t.m.column or t.m.symbols[0] != "unwrap" or t.m.endpoints[0]
            or t.m.line != t.m.end):
        return
    a = only(a for a in line if a.m.role == "arrow" and a.m.endpoints == t.m.endpoints
             and a.m.symbols == t.m.symbols and a.m.lane == t.m.lane)
    if not a or not all(on_site(b, x, mark) for mark in (t.m, a.m) for x in (c.result, n, outer.result)):
        return
    return t, a


def direct(b, c, outer, n, t, a):
    """The complete conditional transfer is on the arrow alone."""
    j = outer.result
    p = b.events[j]["place"]
    l = p["local"]
    if (p["projection"] or not l or not b.root(l) or not b.v[l]["immutable_ref"]
            or b.v[l]["ty"] != erased(b.events[j]["type"]) or b.v[l]["guard_ref"]
            or b.rows[j]["rule"] or b.reasons[j] or not t.match("unwrap", "unwrap")):
        return
    dest = endpoint(b, outer, j, [], a.m)
    if not dest or dest[1] or dest[0] != b.root(l):
        return
    # This let receives different references from the two arms.
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if"
               and h[0] <= outer.written[0] < outer.written[1] <= h[1])
    key = b.binding(a.m, a.m.endpoints[1])
    if (not leg or not key or len(b.defs[l]) != 2 or not only(
            h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == leg[7:9]
            and h[6:10] == b.d.decls[key] and h[10:12] == (key.start, key.stop))):
        return
    other = only(h for h in b.d.hir["leg"] if h[4:6] == leg[4:6] and h[-1] == "else")
    rival = only(x for x in b.defs[l] if x != j)
    if (not other or rival is None or b.events[rival]["place"] != p
            or not other[0] <= b.site(rival)["span"][0] < b.site(rival)["span"][1] <= other[1]):
        return
    name = dest[0]
    fn = c.function
    ex = f"{name} receives unwrap’s immutable reference, with {fn}’s result passed to unwrap."
    br = f"{name} gets unwrap’s result (pass {fn}’s result to unwrap)."
    hit = a.match(quote(ex), quote(br))
    head = agreement(a, hit)
    if (head and head != "On this path, "
            and all(condition(b, x, a.m, head) for x in (c.result, n, j))
            and not condition(b, rival, a.m, head)):
        return hit


def unwrapped(b, c, outer, n, t, a):
    link = returned(b, outer.result)
    if not link or b.events[link[1]]["kind"] != "Shared":
        return
    route = transfer(b, outer, link[2])
    if not route:
        return
    put, sent = route
    via = [*link[1:], *sent]
    if not all(on_site(b, x, mark) for mark in (a.m, t.m) for x in via):
        return
    dest = endpoint(b, outer, put, sent, a.m)
    if not dest or dest[1]:
        return
    name = dest[0]
    fn = c.function
    hit = t.match("[Tt]he result of " + quote(fn+" goes to unwrap."),
                  quote(fn+"’s result goes to unwrap."))
    head = agreement(t, hit)
    arrow = a.match(name+quote(" gets an immutable reference by reborrowing unwrap’s result."),
                    name+quote(" gets a reborrow of unwrap’s result."))
    if (head not in (None, "On this path, ") and agreement(a, arrow) == head
            and all(check_path(b, x, t.m, head) for x in (c.result, n, outer.result))
            and all(check_path(b, x, a.m, head) for x in (outer.result, *via))):
        return [hit, arrow], via


def option_relays(b):
    for z in b.kind["CallResult"]:
        if b.events[z]["callee"] != "std::ops::Deref::deref":
            continue
        data = chain(b, z)
        if not data:
            continue
        q, c, outer, n, via = data
        if any(b.reasons[j] or b.rows[j]["rule"] for j in (c.result, n)):
            continue
        pair = arrows(b, c, outer, n)
        if not pair:
            continue
        hit = direct(b, c, outer, n, *pair)
        if hit:
            b.record([c.result, n, outer.result], [hit], "slice option unwrapped into a binding", via=via)
            continue
        joined = unwrapped(b, c, outer, n, *pair)
        if joined:
            hits, tail = joined
            b.record([c.result, n], hits, "slice option unwrapped before reborrow",
                     via=[*via, outer.result, *tail], unbound={hits[0][0]: "fn", hits[1][0]: "arrow"})
