"""Index as an operand of an equality assertion.

Macro-generated branches have the call's entire span. Prove the
index supplies the operand before the comparison. Keep user-written
control flow separate and require the real expression in both styles.
"""
from rv3_arguments import sole
from rv3_assertions import side
from rv3_borrows import erased, macro_call
from rv3_link_index import subscript
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import subject
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_receipts import inputs


def operand(b, q):
    j = sole(b, q.result, {"Borrow"})
    if j is None:
        return
    e = b.events[j]
    p = e["place"]
    mac = macro_call(b, j)
    if (not mac or mac[1] != "assert_eq" or e["kind"] != "Shared" or not same_loan(b, e)
            or p["local"] != b.events[q.result]["place"]["local"] or p["projection"][:1] != ["deref"]
            or not b.reaches(q.result, j) or not path_to(b, q.result, j)):
        return
    a, z = mac[2]
    if (not a < q.op[0] < q.op[1] < z or not b.d.source[a:z].startswith(b"assert_eq!(")
            or not b.d.source[a:z].endswith(b")")):
        return
    if only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "index"
            and h[2] == q.op[2] and b.d.source[h[0]:h[1]].decode() == q.text) != q.op:
        return
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[0] <= q.op[0] < q.op[1] <= h[1]]
    if (sorted(h[-1] for h in legs) != ["if", "match"]
            or any(h[:2] != mac[2] or h[:4] != h[7:11] or h[:4] != h[11:15] for h in legs)):
        return
    k = only(k for k in b.kind["Assignment"] if macro_call(b, k) == mac and not b.events[k]["place"]["projection"]
             and (agg := b.events[k].get("aggregate")) and agg["kind"] == "tuple" and agg["arity"] == 2)
    if k is None:
        return
    args = inputs(b, k)
    if not args or set(args) != {0, 1}:
        return
    for arg in args.values():
        read = b.events[arg]
        if (read["k"] != "Move" or not read["copy_type"] or not read["move_out"]
                or read["place"]["projection"] or read["fields"] or macro_call(b, arg) != mac):
            return
    left, right = [side(b, k, h, args[h], mac) for h in (0, 1)]
    if (not left or not right or left[2] != right[2] or left[0] == right[0]
            or macro_call(b, left[2]) != mac or not path_to(b, k, left[2])):
        return
    if j == left[0]:
        pos, how = "left", left[1]
    elif j == right[0]:
        pos, how = "right", right[1]
    else:
        return
    arg = b.events[args[0 if pos == "left" else 1]]
    src, target = erased(b.events[q.result]["type"]), erased(arg["type"])
    if arg["place"] != e["store"] or not target.startswith("&") or b.events[left[2]]["type"] != "bool":
        return
    if p["projection"] == ["deref", {"field": 0}, "deref"] and e["fields"] == ["0"]:
        if (not src.startswith("&(" + target + ", ") or not only(
                h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == q.op[:2] and h[-1] == 0)):
            return
    elif e["fields"] or not (p["projection"] == ["deref"] and src == target
                              or p["projection"] == ["deref", "deref"] and src == "&" + target):
        return
    return pos, how, [j, k, *args.values(), left[2]]


def receiver(b, q):
    e = b.events[q.loan]
    p = e["place"]
    l = p["local"]
    a, m = b.events[q.stage], b.events[q.moved]
    if (q.mutable or e["k"] != "Borrow" or e["kind"] != "Shared" or e["loan"] is None or not same_loan(b, e)
            or b.v[l]["ref"] or b.v[l]["guard_ref"] or p["projection"] and any(
                not isinstance(x, dict) or set(x) != {"field"} for x in p["projection"])
            or m["ordinal"] != 1 or m["fields"] or b.site(q.loan) != b.site(q.stage)
            or b.site(q.moved) != b.site(q.result)):
        return
    target = erased(b.events[q.result]["type"])
    if not target.startswith("&") or erased(a["type"]) != "&std::vec::Vec<" + target[1:] + ">":
        return
    for t in b.participants[l]:
        mark = t.m
        name = subject(b, q.loan, mark)
        if (not name or name != mark.column or not anchored(b, mark) or mark.lane
                or name != mark.symbols[0].partition("@")[0] or name != b.source(q.loan)
                or any(not dot(b, i, mark) for i in (*q.inputs(), q.result))
                or not check_path(b, q.loan, mark, "")):
            continue
        token = q.op[7] - len(name.split(".")[-1].encode()), q.op[7]
        if (token not in b.d.tokens[mark.handle]
                or q.text != name + b.d.source[q.op[7]:q.op[1]].decode()):
            continue
        hit = clause(t, "", quote(f"Rust borrows {name} immutably for {q.text}."),
                     quote(f"Immutable borrow of {name} for {q.text}."))
        if hit:
            yield t, hit


def index_comparisons(b):
    for n in b.kind["CallResult"]:
        q = subscript(b, n)
        if not q or q.mutable:
            continue
        view = only(receiver(b, q))
        if not view or not (data := operand(b, q)):
            continue
        pos, how, via = data
        t, hit = view
        b.record([q.stage, q.moved], [hit], "index supplies the " + pos + " assertion operand",
                 via=[q.loan, n, *via])
        j = via[0]
        if how != "copy" or b.events[j]["place"]["projection"] != ["deref"]:
            continue
        name = f"The {pos} side of assert_eq! "
        receipt = clause(t, "", quote(name + "uses an immutable reborrow of " + q.text + "."),
                         quote(name + "reborrows " + q.text + "."))
        if receipt:
            b.record([n], [hit, receipt], "assertion reborrows the indexed result",
                     via=[*q.inputs(), *via])
