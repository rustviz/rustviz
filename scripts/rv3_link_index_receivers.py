"""Indexing through a reference, then borrowing the indexed place for a method.

Supplying the receiver does not by itself state what happens to the
indexing result. Require that result's own reborrow and method as well.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_link_address import reaches_call
from rv3_link_branch_products import continues, record
from rv3_link_deref import includes
from rv3_link_index import displayed_index, subscript
from rv3_link_issuance import paired, reference, subject
from rv3_link_payloads import agreement
from rv3_link_phases import input_call, reservation
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import written_row


def same_loan(b, e):
    if e["loan"] is None:
        # reference() checks the unindexed shared reborrow and its region.
        return e["kind"] == "Shared"
    loan = b.raw["loans"][e["loan"]]
    return all(e[k] == loan[k] for k in ("at", "kind", "loan", "place", "store"))


def inputs(b, q):
    e = b.events[q.loan]
    p = e["place"]
    v = b.v[p["local"]]
    if (e["k"] != "Borrow" or not same_loan(b, e) or e["fields"] or p["projection"] not in ([], ["deref"])
            or b.site(q.loan) != b.site(q.stage) or b.site(q.moved) != b.site(q.result)
            or b.events[q.moved]["ordinal"] != 1 or b.events[q.moved]["fields"]):
        return
    ty = v["ty"]
    action = "borrow"
    if p["projection"]:
        if not v["ref"] or not ty.startswith("&"):
            return
        if v["immutable_ref"]:
            if q.mutable or e["loan"] is not None or ty.startswith("&mut "):
                return
            ty, action = ty[1:], "reborrow"
        else:
            if e["loan"] is None or not ty.startswith("&mut "):
                return
            ty = ty[5:]
    elif v["ref"] or e["loan"] is None:
        return
    prefix, how, kind = ("&mut ", "mutably", "[Mm]utable") if q.mutable else ("&", "immutably", "[Ii]mmutable")
    if erased(b.events[q.stage]["type"]) != prefix + ty:
        return
    for t in b.participants[p["local"]]:
        m = t.m
        label = subject(b, q.loan, m)
        if not label or not all(dot(b, i, m) for i in (*q.inputs(), q.result)):
            continue
        k = m.binding
        if (label != ("*" if p["projection"] else "") + m.column
                or m.column != k.name or b.source(q.loan) != k.name
                or not {q.op[6:8], (k.start, k.stop)} <= b.d.tokens[m.handle]):
            continue
        expr = displayed_index(b, q, m)
        hit = paired(b, q.loan, t, quote(f"Rust {action}s {label} {how} for {expr}."),
                     kind + quote(f" {action} of {label} for {expr}."))
        if agreement(t, hit) is not None:
            yield t, hit


def consumer(b, q):
    j = sole(b, q.result, {"Reservation" if q.mutable else "Borrow"})
    if j is None:
        return
    r, e = b.events[q.result], b.events[j]
    s = b.site(j)
    if (not same_loan(b, e) or e["place"] != dict(r["place"], projection=["deref"]) or e["fields"]
            or s["macros"] or s["span"] != s["callsite"] or tuple(s["span"]) != q.op[:2]):
        return
    if q.mutable:
        ph = reservation(b, j)
        if not ph or not ph.method():
            return
        a, m, c = ph.store, ph.move, ph.invoke
        via = ph.cuts()
    else:
        a = reference(b, j)
        if a is None or not b.events[a]["auto_ref"] or e["kind"] != "Shared":
            return
        m = sole(b, a, {"Move"})
        if m is None or not b.events[m]["move_out"] or not b.events[m]["copy_type"]:
            return
        c = input_call(b, a, m)
        via = (j, a, m)
    if (not c or c.written[-1] != "method" or not c.block["method"] or c.target() != c.function
            or c.args.get(1) != m or erased(b.events[a]["type"]) != erased(r["type"])
            or c.block["callee"] != b.events[c.result]["callee"]
            or not includes(b, q.loan, c.result) or not includes(b, j, c.result)
            or not reaches_call(b, j, c) or written_row(b, m) != q.op[2]):
        return
    return via, m, c


def index_receivers(b):
    for i in b.kind["CallResult"]:
        q = subscript(b, i)
        if not q:
            continue
        view = only(inputs(b, q))
        if not view:
            continue
        t, hit = view
        p = b.events[q.loan]["place"]
        if p["projection"] and not b.v[p["local"]]["immutable_ref"]:
            record(b, [q.stage, q.moved], [hit], "indexed receiver borrowed through a mutable reference",
                   [q.loan, q.result])
        use = consumer(b, q)
        if not use:
            continue
        via, m, c = use
        how, kind = ("mutably", "[Mm]utable") if q.mutable else ("immutably", "[Ii]mmutable")
        expr = displayed_index(b, q, t.m)
        receipt = t.match(quote(f"{c.function} reborrows {expr} {how}."),
                          kind + quote(f" reborrow of {expr} for {c.function}."))
        if (continues(t, receipt, agreement(t, hit)) and all(dot(b, j, t.m) for j in (*via, c.result))
                and all(a + 1 == z for (a, _), (z, _) in zip(hit[1:], receipt[1:], strict=True))):
            record(b, [q.result, m], [hit, receipt], "indexed place reborrowed for the method receiver",
                   [*q.inputs(), *via, c.result])
