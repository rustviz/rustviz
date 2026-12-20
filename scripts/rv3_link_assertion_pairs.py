"""An explicit pair of copies on one side of an assertion.

Locate both tuple operands of the comparison in the expansion. Follow
the one written as a pair to its two source bindings, including uses
of shadowed variables. Credit only construction of that written pair.
"""
from rv3_assertions import side
from rv3_borrows import erased, issue_store, macro_call
from rv3_contact import action, anchors, on_site
from rv3_destruction import ord_name
from rv3_link_branch_products import live
from rv3_link_index_receivers import same_loan
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_link_variant_refs import origins
from rv3_observe import only, quote
from rv3_receipts import inputs
from rv3_transfers import using


def comparison(b, pack):
    mac = macro_call(b, pack)
    w = b.events[pack]
    if (not mac or mac[1] not in ("assert_eq", "assert_ne")
            or w.get("aggregate") != dict(kind="tuple", arity=2, constants=[])
            or w["place"]["projection"] or not b.scratch(w["place"]["local"])):
        return
    args = inputs(b, pack)
    if not args or args.keys() != {0, 1}:
        return
    sides = [side(b, pack, n, args[n], mac) for n in range(2)]
    if (not all(sides) or sides[0][0] == sides[1][0] or sides[0][2] != sides[1][2]
            or any(s[1] != "borrow" for s in sides)):
        return
    cmp = sides[0][2]
    e = b.events[cmp]
    if (macro_call(b, cmp) != mac or e["k"] != "CallResult" or e["type"] != "bool"
            or e["arity"] != 2 or e["callee"] != "std::cmp::PartialEq::eq" or not path_to(b, pack, cmp)):
        return
    for pos, (n, _, _) in enumerate(sides):
        r = b.events[args[pos]]
        if (not same_loan(b, b.events[n]) or not live(b, n, pack) or not live(b, n, cmp)
                or macro_call(b, args[pos]) != mac or not r["copy_type"] or r["place"]["projection"]
                or r["place"] != b.events[n]["store"] or not b.reaches(issue_store(b, n), args[pos])):
            return
    return mac, [s[0] for s in sides], cmp


def source(b, n, span, mac, pos, which):
    e = b.events[n]
    l = e["place"]["local"]
    v = b.v[l]
    if (not v["copy_type"] or v["guard_ref"] or v["needs_drop"] or not b.root(l)
            or e["place"]["projection"] or e["k"] != "Copy" or not e["copy_type"]
            or e["fields"] or e["move_out"] or e["ordinal"] != 0 or v["ty"] != erased(e["type"])
            or v["ref"] and not v["immutable_ref"] or tuple(b.site(n)["span"]) != span):
        return
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == span)
    if not use or use[-1] != b.source(n):
        return
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        if (not dot(b, n, m) or m.lane or name != m.column or m.symbols[0].partition("@")[0] != name
                or not anchored(b, m) or span not in b.d.tokens[m.handle] or name != use[-1]
                or use[5:9] != (key.start, key.stop, key.line, key.line)
                or not only(h for h in b.d.hir["definition"] if h[:4] == use[5:9] and h[4] == b.owner
                            and h[-1] == name) or b.d.equivalent[b.body, key.start, key.stop] != [key]):
            continue
        noun = "immutable reference" if v["ref"] else "value"
        copy = t.match(quote(f"This copies the {noun} in {name}."), quote(f"Copy from {name}."))
        tail = quote(f"a copy of {name} for the {ord_name(pos)} field of {mac[1]}!’s {which} operand.")
        sent = t.match("This supplies " + tail, "Compare using " + tail)
        if (agreement(t, copy) == agreement(t, sent) == ""
                and all(x[0] == 0 and y[0] + 1 == len(words) and all(not p for p, _ in words)
                        for x, y, words in zip(copy[1:], sent[1:], action(b,t,key).words, strict=True))):
            yield copy, sent


def operand(b, mac, borrow, which):
    r = b.events[borrow]
    l = r["place"]["local"]
    v = b.v[l]
    i = only(b.defs[l])
    if (not b.scratch(l) or not v["copy_type"] or v.get("product_fields") != 2 or v["needs_drop"]
            or i is None or r["place"]["projection"] or r["fields"] or r["loan"] is None
            or b.users[l] != [borrow] or not b.reaches(i, borrow) or not path_to(b, i, borrow)):
        return
    e = b.events[i]
    s = b.site(i)
    a, z = mac[2]
    x, y = s["span"]
    head = (mac[1] + "!(").encode()
    if (e["k"] != "Assignment" or e["place"] != r["place"] or e["fields"] or e["unsize_slice"]
            or e.get("aggregate") != dict(kind="tuple", arity=2, constants=[]) or e["repr"]["glue"]
            or e["successor"] or v["ty"] != erased(e["type"]) or s != v["source"]
            or s["macros"] or s["lowering"] or s["span"] != s["callsite"] or not a < x < y < z
            or not b.d.source[a:z].startswith(head) or b.d.source[z-1:z] != b")"
            or not only(q for q in b.d.hir["product_expr"] if q[4] == b.owner
                        and q[:2] == (x, y) and q[6:] == ("tuple", 2))):
        return
    before, after = b.d.source[a+len(head):x].strip(), b.d.source[y:z-1].strip()
    if which == "left":
        if before or not after.startswith(b","):
            return
    elif after or not before.endswith(b","):
        return
    args = inputs(b, i)
    if not args or args.keys() != {0, 1}:
        return
    ids, refs, types = [i], [], []
    for pos in range(2):
        j = args[pos]
        span = member(b, i, j)
        if not span or b.site(j) != s:
            return
        k = only(origins(b, j, span) or ())
        n = using(b, k) if k is not None else None
        if (n is None or not b.events[j]["copy_type"] or b.site(n) != b.site(k)
                or b.events[k]["fields"] or b.events[k]["unsize_slice"]
                or b.events[n]["repr"] != b.events[k]["repr"]
                or erased(b.events[n]["type"]) != erased(b.events[j]["type"])):
            return
        proof = only(source(b, n, span, mac, pos, which))
        if not proof or not on_site(b, borrow, b.by_target[proof[0][0]].m):
            return
        ids.extend((n, k, j))
        refs.extend(proof)
        types.append(erased(b.events[n]["type"]))
    if (len(set(ids)) == 7 and refs[0][0] != refs[2][0] and v["ty"] == "(" + ", ".join(types) + ")"
            and erased(b.events[issue_store(b, borrow)]["type"]) == "&" + v["ty"]):
        return ids, refs


def assertion_pairs(b):
    for pack in b.kind["Assignment"]:
        if not b.events[pack].get("aggregate") or not (data := comparison(b, pack)):
            continue
        mac, sides, cmp = data
        for n, which in zip(sides, ("left", "right"), strict=True):
            part = operand(b, mac, n, which)
            if part and not any(b.rows[q]["rule"] or b.reasons[q] for q in part[0]):
                b.record(*part, "copies forming a comparison operand", via=[n, pack, cmp])
