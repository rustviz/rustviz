"""An explicit Deref feeds one identified formatting slot.

The return of the conversion is consumed by FormatLiteral. Trace the
same slot through the trait call and the argument array to the print
call that ends the loan of the original receiver.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, formatting_macro, macro_call
from rv3_calls import call
from rv3_contact import field_at, on_site, resolved_use
from rv3_link_call_ends import continuous, formatting_input
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_link_o_dereferencing import receipt, receiver, syntax
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_observe import only
from rv3_paths import check_path


def token(b, q, m):
    i = q.first
    p = b.events[i]["place"]
    l = p["local"]
    k = m.binding
    span = tuple(b.site(i)["span"])
    name = b.source(i)
    if (m.column != name or b.source(q.result) != "*"+name
            or b.d.by_definition.get((b.body, k.start, k.stop)) != k
            or m.endpoints != (m.handle, None) or m.symbols[1]):
        return
    u = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[0] == span[0] and h[1] <= span[1]
             and h[5:7] == (k.start, k.stop) and h[-1] == k.name)
    if not u or not resolved_use(b, l, list(u[:2]), True):
        return
    root = only(h for h, key in b.d.chosen.items() if key == k and b.d.columns.get(h) == k.name
                and {(k.start, k.stop), u[:2]} <= b.d.tokens[h])
    if not root:
        return
    if not p["projection"]:
        if m.handle == root and u[:2] == span:
            return name
        return
    step = only(p["projection"])
    if not isinstance(step, dict) or set(step) != {"field"}:
        return
    f = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == span and h[6:8] == u[:2])
    if (f and field_at(b.d.members[k], (step["field"],)) == f[-1]
            and name == k.name+"."+str(f[-1]) and (u[1]+1, span[1]) in b.d.tokens[m.handle]):
        return name


def chain(b, n):
    q = receiver(b, n)
    if (not q or q.mutable or syntax(b, q) != "star" or b.events[q.first]["loan"] is None
            or b.events[q.moved]["ordinal"] != 1):
        return
    j = sole(b, n, {"Borrow"})
    if j is None or not (mac := formatting_macro(b, j)):
        return
    r = b.events[j]
    w = reference(b, j)
    if (w is None or r["place"] != dict(b.events[n]["place"], projection=["deref"]) or r["fields"]
            or r["loan"] is not None or not b.events[w]["auto_ref"]
            or erased(b.events[w]["type"]) != erased(b.events[n]["type"])
            or b.site(j) != b.site(w) or b.site(j)["span"] != b.site(n)["span"] or not path_to(b, n, j)):
        return
    end = only(k for k in b.kind["LoanEnd"] if edge_matches(b, q.first, k))
    if end is None or not continuous(b, q.first, end) or macro_call(b, end) != mac:
        return
    c = call(b, end)
    if (not c or not includes(b, j, c.result) or b.events[end]["successor"] != b.events[c.result]["successor"]
            or c.block["callee"] != b.events[c.result]["callee"]
            or not (pack := formatting_input(b, j, w, c))):
        return
    return q, mac[1]+"!", [j, w, *pack[1], c.result, end]


def formatted_derefs(b):
    for n in b.kind["CallResult"]:
        route = chain(b, n)
        if not route:
            continue
        q, label, via = route
        start = only(receipt(b, q, "star"))
        if not start:
            continue
        hit = start[0]
        t = b.by_target[hit[0]]
        cue = agreement(t, hit)
        name = token(b, q, t.m)
        if (not name or hit[1:] != ([0, 1], [0, 1]) or any(len(seq) != 2 for seq in t.words)
                or not all(on_site(b, k, t.m) and check_path(b, k, t.m, cue)
                           for k in (*q.steps(), via[0], via[1], *via[-2:]))):
            continue
        end = "The immutable borrow of "+name+" ends "
        if (t.words[0][1] == ("", end+"when the call in "+label+" returns.")
                and t.words[1][1] == ("", end+"on return in "+label+".")
                and all(not b.rows[k]["rule"] and not b.reasons[k] for k in (q.store, q.moved, n))):
            # "for *md" identifies the input to the dereference.
            # The result reference is a separate, unstated operation.
            b.record([q.store, q.moved], [(t.target, [0, 2], [0, 2])],
                     "explicit dereference used by this formatting slot", via=[q.first, n, *via])
