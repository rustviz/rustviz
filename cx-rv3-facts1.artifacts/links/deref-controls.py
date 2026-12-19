"""Cross-check the source, the actual conversion and its claimed consumer."""
from observe_case import Trial, only, replace, summary
from rv3_calls import call
from rv3_inventory import loc
from rv3_link_deref import consumer, conversion, dereferences


def trial(file, owner, n, old, new):
    a = Trial(dereferences, file, owner, n)
    b = a.b
    q = conversion(b, n)
    c = call(b, n)
    pos = a.claim[1][0][0]
    m = b.by_target[pos].m
    other = [k for k, y in enumerate(a.d.marks) if y.hit and y.words == m.words and y.line == m.line]
    if len(other) == 1:
        a.wording(old, new, 0)
        a.detach(0)
    else:
        a.equivalent(0, old, new)
    for attr, val in (("line", 9999), ("end", 9999), ("lane", "9999.1"), ("hit", None), ("column", "other"),
                      ("role", "arrow"), ("endpoints", ("other", None))):
        a.reject([(a.d.marks, k, replace(a.d.marks[k], **{attr: val})) for k in other], attr)
    a.reject([(b.d.hir, "use", [])], "no lender use")
    a.reject([(c.block, "method", False)], "free call")
    a.reject([(c.block, "call_source", "Normal")], "explicit Deref")
    a.reject([(c.block["arguments"][0], "span", [0, 1])], "receiver span")
    a.change(q.first, "place", dict(local=0, projection=[]))
    a.change(q.first, "store", dict(local=0, projection=[]))
    a.change(q.store, "op", "Use")
    if q.adjustment:
        a.reject([(b.d.hir, "address", [])], "missing address")
        a.change(q.adjustment[0], "place", dict(local=0, projection=["deref"]))
        a.change(q.adjustment[1], "type", "&usize")
        a.change(q.store, "auto_ref", True)
    a.change(q.moved, "move_out", [])
    a.change(q.moved, "ordinal", 0)
    a.change(q.moved, "copy_type", q.mutable)
    a.change(n, "place", dict(local=0, projection=[]))
    a.change(n, "arity", 2)
    a.change(n, "callee", "other")
    original = only(x for x in b.raw["events"] if x == b.events[n])
    v = b.v[original["place"]["local"]]
    fake = "&mut [bool]" if q.mutable else "&u8"
    a.reject([(original, "type", fake), (v, "ty", fake)], "wrong referent type")
    for issue in (q.first, *q.adjustment[:1]):
        e = b.events[issue]
        region = b.raw["inferred" if e["loan"] is None else "indexed"]
        a.reject([(region, str(e["region"]), loc(e["at"]) + "}")], "loan misses conversion")
    return a, q


def actual(file, owner, n, old, new):
    a, q = trial(file, owner, n, old, new)
    b = a.b
    c, slot, seq = consumer(b, q)
    j = seq[0]
    a.reject([(a.d.hir, "application", [])], "no application")
    a.reject([(a.d.hir, "argument", [])], "no HIR argument")
    a.reject([(c.block["arguments"][slot - 1], "span", [0, 1])], "wrong method input")
    a.change(j, "place", dict(b.events[j]["place"], projection=[]))
    a.change(seq[1], "auto_ref", False)
    a.change(seq[-1], "ordinal", 0)
    a.change(seq[-1], "move_out", [])
    a.change(c.result, "callee", "other")
    e = b.events[j]
    region = b.raw["inferred" if e["loan"] is None else "indexed"]
    a.reject([(region, str(e["region"]), loc(e["at"]) + "}")], "reborrow misses method")
    if q.mutable:
        assert b.events[seq[2]]["k"] == "Activation" and all(b.rows[r]["rule"] == "C8" for r in seq)
        a.reject([(b.raw["loans"][e["loan"]], "activate", [0, 999])], "wrong activation")
        a.change(seq[2], "place", dict(local=0, projection=[]))
    if q.adjustment:
        raw = only(d for d in b.d.bodies.values() if d["name"] == c.block["callee"])
        var = raw["vars"][slot]
        a.reject([(var, "ty", "&bool")], "wrong parameter type")
        a.reject([(var, "names", [])], "wrong parameter")
    return a


a, q = trial("box_deref_reborrow_holders", 7, 12, "Deref on s", "Deref on b")
assert a.claim[0] == (2, 3, 4, 11, 13, 12) and not a.b.reasons[32]
a.wording("reference to str", "reference to i32")
a, q = trial("aggregate_operand_loans_1657", 25, 5, "Deref on *s", "Deref on s")
assert a.claim[0] == (1, 2, 6, 5) and not a.b.reasons[10]
a, q = trial("branch_destructure_lenders_1405", 6, 22, "c is true", "c is false")
a.wording("Deref on s1", "Deref on s2")
a = actual("assign_field_of_method_result", 5, 12, "last_mut", "first_mut")
assert a.claim[0] == (10, 11, 13, 12)
actual("get_mut_write_861", 6, 18, "get_mut", "get")
a = actual("rv3_issues/1686_e_nested_let_chains_body", 3, 42, "v.len() > 1", "v.len() > 2")
a.wording("slice from v", "slice from w")
actual("lifetime_inside_arg_1084", 5, 9, "*names", "names")
a = actual("alias_d_later", 9, 21, "c in two", "e in two")
a.wording("d in two", "c in two")
assert a.claim[1][0][1:] == ([0, 2], [0, 2])
a = actual("alias_d_later", 9, 48, "d in two", "e in two")
assert a.claim[1][0][1:] == ([2, 2], [2, 2])
actual("alias_d_repeat", 9, 45, "On each pass", "After the loop")
actual("edition2024/chain_assigns_ref_lenders_1068", 6, 53, "x in longest", "y in longest")
a = actual("combos/disjoint_fields_through_nested_box_vs_custom_deref", 20, 23, "reached through *rb", "reached through *ra")
a.wording("push_str", "push")
summary()
