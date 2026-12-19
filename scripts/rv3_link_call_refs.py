"""Reborrows of a call result, including a reference returned to the caller.

The argument relationships of the function are irrelevant. Follow its
actual output, the Ref instruction on success, and any store of that Ref.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import access_name, column, field_at, on_site, qualifier, resolved_use
from rv3_inventory import region_points
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import check_path, written_row
from rv3_receipts import binding_end
from rv3_transfers import using
from rv3_writes import written


def returned(b, i):
    c = call(b, i)
    if (ordinary(b, c) and c.result == i and c.written[-1] in ("method", "call")
            and bool(c.block.get("method")) == (c.written[-1] == "method")):
        return reborrow(b, c)


def reborrow(b, c):
    """Check the result of an independently resolved invocation."""
    i = c.result
    result = b.events[i]
    p = result["place"]
    l = p["local"]
    if p["projection"] or not b.scratch(l) or not b.v[l]["ref"]:
        return
    n = sole(b, i, {"Borrow"})
    if n is None or result["successor"] != b.events[n]["at"] or not path_to(b, i, n):
        return
    q = b.events[n]
    if (q["place"] != dict(local=l, projection=["deref"]) or q["store"]["projection"]
            or b.site(n)["span"] != c.site["span"] or b.site(n)["callsite"] != c.site["span"]
            or b.site(n)["macros"]):
        return
    a = issue_store(b, n)
    if a is None or issued(b, a) != n or not b.events[a]["auto_ref"]:
        return
    shared = q["kind"] == "Shared"
    ty = b.v[l]["ty"]
    if (not erased(result["type"]) == ty == erased(b.events[a]["type"])
            or not ty.startswith("&") or ty.startswith("&mut ") == shared
            or b.v[l]["immutable_ref"] != shared or b.v[l]["copy_type"] != shared):
        return
    if shared:
        if q["loan"] is not None or any(v["at"] == q["at"] for v in b.raw["loans"]):
            return
        data = b.raw["inferred"]
    else:
        if q["loan"] is None or b.raw["loans"][q["loan"]].get("activate"):
            return
        data = b.raw["indexed"]
    if tuple(q["at"]) in region_points(data.get(str(q["region"]), "")):
        return c, n, a


def transfer(b, c, a):
    """Separate a reborrow in place from an unnamed RHS moved into a place."""
    store = b.events[a]
    k = store["place"]["local"]
    if not b.scratch(k):
        return a, []
    sent = sole(b, a, {"Move"})
    if sent is None or b.definition(sent) != a or not path_to(b, a, sent):
        return
    e = b.events[sent]
    put = only(b.peers(e["at"], "Assignment"))
    if put is None or using(b, put) != sent:
        return
    w = b.events[put]
    edit = written(b, put)
    if (not b.root(w["place"]["local"]) or not edit or edit[-1] != "assign"
            or list(edit[10:12]) != c.site["span"] or b.site(put)["macros"]
            or not b.site(put)["span"] == b.site(put)["callsite"] == list(edit[:2])
            or e["place"] != store["place"] or not e["move_out"] or w["unsize_slice"]
            or e["copy_type"] != b.v[k]["copy_type"] or e["type"] != store["type"]
            or erased(w["type"]) != b.v[k]["ty"]):
        return
    return put, [sent, put]


def assignment(b, put, key):
    """Match every named field, including the base's HIR definition."""
    span = written(b, put)[6:8]
    w = b.events[put]
    path = w["place"]["projection"]
    if len(path) != len(w["fields"]):
        return False
    for size in range(len(path), 0, -1):
        part = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == span)
        if not part or any(not isinstance(step, dict) or "field" not in step for step in path):
            return False
        indices = tuple(step["field"] for step in path[:size])
        if not str(part[-1]) == w["fields"][size-1] == field_at(b.d.members[key], indices):
            return False
        span = part[6:8]
    return resolved_use(b, key.local, list(span), True) and bool(only(
        u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == span and u[-1] == key.name
        and u[5:7] == (key.start, key.stop)))


def endpoint(b, c, put, sent, m):
    """Return the subject and the exact timing phrase for this destination."""
    w = b.events[put]
    k = w["place"]["local"]
    if (m.role != "arrow" or m.line != m.end or m.endpoints[0] is not None
            or m.symbols[0] != c.target() or m.line != c.written[8]):
        return
    if k == 0:
        if (sent or m.symbols[1] != "caller" or m.endpoints[1] is not None or b.body != b.owner
                or b.raw["kind"] not in ("Fn", "AssocFn") or w["place"]["projection"]
                or not only(h for h in b.d.hir["body"] if h[4] == b.body
                            and h[0] <= c.written[0] < c.written[1] <= h[1])):
            return
        return "[Tt]he return value", ""
    key = b.binding(m, m.endpoints[1])
    name = access_name(b, put, m, 1)
    if (not name or not key or key.body != b.body or key.local != k
            or name != column(b, k, m, 1, field=True) or name != m.symbols[1].split("@")[0]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    if sent:
        if assignment(b, put, key):
            return quote(name), ""
        return
    last = binding_end(b, put, key)
    pat = b.v[k].get("pattern")
    if (not last or last < m.line or not pat or pat["macros"] or pat["span"] != pat["callsite"]
            or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[6:10] == b.d.decls[key]
                and h[0] <= c.written[0] < c.written[1] <= h[1] and list(h[10:12]) == pat["span"]
                and h[10] <= key.start < key.stop <= h[11])):
        return
    if last == m.line:
        return quote(name), ""
    label = only(no for no, row in b.d.physical.items() if row == last)
    if label:
        return quote(name), " once the let ends on L" + str(label)


def call_refs(b):
    for i in b.kind["CallResult"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        proof = returned(b, i)
        if not proof:
            continue
        c, n, a = proof
        path = transfer(b, c, a)
        if not path:
            continue
        put, sent = path
        indices = [i, n, a, *sent]
        # No ordinal in this caption. Repeated calls on this row
        # would need additional wording distinguishing the result.
        if only(h for h in b.d.hir["application"] if h[8] == c.written[8]
                and b.d.source[h[6]:h[7]].decode().split("::")[-1] == c.function) != c.written:
            continue
        shared = b.events[n]["kind"] == "Shared"
        label = "an immutable" if shared else "a mutable"
        k = b.events[put]["place"]["local"]
        for t in b.lines[written_row(b, i)]:
            m = t.m
            dst = endpoint(b, c, put, sent, m)
            if not dst or not all(on_site(b, j, m) for j in indices):
                continue
            head, timing = dst
            for fn in c.names():
                source = fn + "’s result" + timing + "."
                hit = t.match(head + quote(" gets " + label + " reference by reborrowing " + source),
                              head + quote(" gets a reborrow of " + source), context=qualifier(b, put))
                prefix = agreement(t, hit)
                if (prefix is None or prefix == "On this path, " and not m.lane
                        or not check_path(b, i, m, prefix) or not check_path(b, n, m, prefix)):
                    continue
                # A direct named initializer has its own state receipt.
                # Use the arrow there only for the call and the reborrow.
                effects = indices if sent or not k else [i, n]
                claim = [j for j in effects if not b.rows[j]["rule"] and not b.reasons[j]]
                reason = ("stored reborrow of a call result" if sent else
                          "returned reborrow of a call result" if not k else
                          "binding reborrows a call result")
                b.record(claim, [hit], reason, via=[j for j in indices if j not in claim],
                         unbound=None if k else "arrow")
                break
            else:
                continue
            break
