"""A named binding obtains a value from a private RHS temporary.

Read only the delivery and the store at the named assignment. A receipt
of a reference cannot locate its original lender. A receipt of an enum
cannot identify a payload. Require the actual input to have no fields.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import anchors, indefinite, resolved_use
from rv3_link_branch_products import record
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_inner_values import credited
from rv3_link_issuance import reference
from rv3_link_patterns import path_to
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_receipts import article, inputs
from rv3_transfers import using
from rv3_writes import written


def prepare(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    n = using(b, i)
    if n is None or p["projection"] or e["fields"] or not b.root(l):
        return
    edit = written(b, i)
    if (not edit or edit[-1] != "assign" or tuple(b.site(i)["span"]) != edit[:2]
            or not resolved_use(b, l, list(edit[6:8]), True)):
        return
    a = b.definition(n)
    if a is None or sole(b, a) != n or not path_to(b, a, n):
        return
    r = b.events[n]
    q = b.events[a]
    v = b.v[l]
    w = b.v[r["place"]["local"]]
    if (r["k"] != "Move" or not r["move_out"] or r["fields"] or r["place"] != q["place"]
            or r["type"] != q["type"] or v["ty"] != erased(r["type"]) or v["ty"] != erased(e["type"])
            or w["ty"] != v["ty"] or v["copy_type"] != r["copy_type"] or v["copy_type"] != w["copy_type"]
            or b.site(n) != b.site(i) or any(b.site(j)["macros"] or b.site(j)["span"] != b.site(j)["callsite"]
                                           for j in (i, a)) or tuple(b.site(a)["span"]) != edit[10:12]):
        return
    return n, a, edit


def local_input(b, j, edit):
    # A destructuring assignment expands to one synthetic assignment
    # per bound place. Both uses have that place's source span. Insist
    # on a second HIR use resolving to the compiler's actual lhs local.
    p = b.events[j]["place"]
    l = p["local"]
    v = b.v[l]
    if edit[6:8] != edit[10:12]:
        # A returned reference needs the independent receipt naming
        # its call. The generic contents sentence must not replace it.
        if v.get("lhs") or edit[7] >= edit[10] or b.applications.get(edit[10:12]):
            return False
        for k in b.defs[l]:
            if b.events[k]["k"] == "CallResult":
                c = call(b, k)
                if (not c or c.written or c.block["call_source"] != "OverloadedOperator"
                        or c.block["callee"] not in ("std::ops::Deref::deref", "std::ops::DerefMut::deref_mut")):
                    return False
        return True
    span = edit[6:8]
    if (not v.get("lhs") or tuple(v["source"]["span"]) != span or edit[:2] != span
            or not v.get("pattern") or not v["pattern"]["span"][0] <= span[0] < span[1] <= v["pattern"]["span"][1]):
        return False
    k = only(b.defs[l])
    return (k is not None and b.events[k]["op"] == "Use" and b.reaches(k, j)
            and only(x for x in b.d.hir["definition"] if x[4] == b.owner and x[:2] == span)
            and only(x for x in b.d.hir["use"] if x[4] == b.owner and x[:2] == x[5:7] == span))


def staged(b, i, a, edit):
    q = b.events[a]
    v = b.v[b.events[i]["place"]["local"]]
    if q["op"] == "Ref":
        j = issued(b, a)
        if (j is None or reference(b, j) != a or not same_loan(b, b.events[j]) or not q["auto_ref"]
                or not v["ref"] or v["immutable_ref"] != (b.events[j]["kind"] == "Shared")
                or not includes(b, j, i) or not local_input(b, j, edit)):
            return
        p = b.events[j]["place"]
        ty = b.v[p["local"]]["ty"]
        if not p["projection"] or b.events[j]["fields"]:
            return
        for step in p["projection"]:
            if step != "deref" or not ty.startswith("&") or not v["immutable_ref"] and not ty.startswith("&mut "):
                return
            ty = ty[5:] if ty.startswith("&mut ") else ty[1:]
        if v["ty"] == ("&" if v["immutable_ref"] else "&mut ") + ty:
            return "gets", indefinite(v), [j]
        return
    if inputs(b, a) != {} or edit[7] >= edit[10]:
        return
    s = q["aggregate"]
    if (s["kind"] != "enum" or s["arity"] or s["fields"] or not s["name"] or s["destructor"]
            or v["ty"].partition("<")[0].split("::")[-1] != s["adt"]
            or b.source(a) not in (s["name"], s["adt"] + "::" + s["name"])):
        return
    return "holds", article(s["adt"]), []


def accepted(b, i, n, a, edit, verb, what):
    p = b.events[i]["place"]
    l = p["local"]
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        span = key.start, key.stop
        if (name != key.name or b.d.by_definition.get((b.body, *span)) != key
                or not {span, edit[6:8]} <= b.d.tokens[m.handle]
                or not only(h for h in b.d.hir["use"] if h[:2] == edit[6:8]
                            and h[4:7] == (b.owner, *span) and h[-1] == name)
                or any(z != i and b.events[z]["place"] == p and dot(b, z, m) for z in b.defs[l])):
            continue
        hit = credited(b, t, [i, n, a], quote(f"{name} now holds {what}."), quote(f"{name} {verb} {what}."))
        if hit:
            yield hit


def staged_receipts(b):
    for i in b.kind["Assignment"]:
        data = prepare(b, i)
        if not data:
            continue
        n, a, edit = data
        shape = staged(b, i, a, edit)
        if not shape:
            continue
        verb, what, extra = shape
        hit = only(accepted(b, i, n, a, edit, verb, what))
        if hit:
            kind = "reference" if extra else "fieldless variant"
            record(b, [i, n], [hit], "named binding receives the staged " + kind, [a, *extra])
