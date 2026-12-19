"""Separate the borrow for [], its result, and the effect through it."""
from observe_case import Trial, only, replace, summary
from rv3_calls import call
from rv3_inventory import loc
from rv3_link_index import indices, subscript


def trial(file, owner, index, result, key):
    a = Trial(indices, file, owner, index)
    b = a.b
    q = subscript(b, result)
    c = call(b, result)
    assert q.text == key
    a.equivalent(0, key, key.replace("[", "[9"))
    pos = a.claim[1][0][0]
    m = a.d.marks[pos]
    copies = [k for k, y in enumerate(a.d.marks) if y.words == m.words and y.hit and y.line == m.line]
    for attr, val in (("column", "other"), ("role", "arrow"), ("lane", "9999.1"), ("hit", None),
                      ("endpoints", ("other", None)), ("line", 9999)):
        a.reject([(a.d.marks, k, replace(a.d.marks[k], **{attr: val})) for k in copies], attr)
    a.reject([(b.d.hir, "operation", [op for op in b.d.hir["operation"] if op != q.op])], "other index")
    a.reject([(b.d.hir, "use", [])], "no lender use")
    a.reject([(c.block, "method", False)], "free call")
    a.reject([(c.block, "call_source", "Normal")], "plain method")
    for arg in c.block["arguments"]:
        a.reject([(arg, "span", q.op[:2])], "wrong operand span")
    a.change(result, "callee", "std::ops::Index::index" if q.mutable else "std::ops::IndexMut::index_mut")
    a.change(result, "arity", 1)
    a.change(result, "place", dict(local=0, projection=[]))
    a.change(q.loan, "place", dict(local=0, projection=[]))
    a.change(q.loan, "store", dict(local=0, projection=[]))
    a.change(q.stage, "op", "Use")
    a.change(q.stage, "auto_ref", False)
    a.change(q.moved, "ordinal", 0)
    a.change(q.moved, "move_out", [])
    a.change(q.moved, "type", "usize")
    e = b.events[q.loan]
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    a.reject([(regions, str(e["region"]), loc(e["at"]) + "}")], "region misses call")
    if 2 in c.args:
        a.change(c.args[2], "move_out", [])
        a.change(c.args[2], "ordinal", 0)
    else:
        a.reject([(b.d.hir, "literal", [])], "missing key")
    return a


# Two uses of v on the same row. The input borrows have distinct receipts.
a = trial("index_assign", 5, 35, 37, "v[0]")
assert a.claim[0] == (35, 36, 38) and not any(a.b.reasons[j] for j in (37, 40, 41))
a = trial("index_assign", 5, 43, 45, "v[2]")
assert a.claim[0] == (43, 44, 46)
a = trial("arm_local_lender_outer_holder_1498", 7, 31, 34, "v[..]")
assert a.claim[0] == (31, 32, 35)
a = trial("approx_element_ref_689", 3, 18, 20, "slots[0]")
assert a.claim[0] == (18, 19, 21) and not a.b.reasons[20]


def write(file, owner, res, key, i, w):
    a = trial(file, owner, res, res, key)
    b = a.b
    assert a.claim[0] == (res, i, w)
    a.wording("an element of v", "an element of w")
    a.change(i, "place", dict(local=b.events[i]["place"]["local"], projection=[]))
    a.change(i, "op", "Cast")
    a.change(i, "type", "bool")
    a.change(i, "successor", [0, 1])
    a.reject([(b.d.hir, "operation", [op for op in b.d.hir["operation"] if op[-1] != "assign"])], "no LHS")
    return a


write("index_assign", 5, 45, "v[2]", 48, 49)
a = write("element_write_in_arm", 3, 36, "v[1]", 39, 40)
a.wording("else branch", "then branch")


def holder(file, owner, res, key, source, name, j):
    a = trial(file, owner, res, res, key)
    b = a.b
    a.detach(1)
    a.wording("for " + name, "for other")
    a.wording("borrows " + source, "borrows other")
    a.reject([(a.d.hir, "address", [])], "no address")
    e = b.events[j]
    a.change(j, "place", dict(e["place"], projection=[]))
    a.change(j, "store", dict(local=0, projection=[]))
    a.change(only(b.peers(e["at"], "Assignment", e["store"])), "op", "Use")
    regs = b.raw["inferred" if e["loan"] is None else "indexed"]
    a.reject([(regs, str(e["region"]), "")], "no reborrow region")
    return a


a = holder("borrow_elem_vec_of_refs_894", 4, 23, "names[i]", "names", "e", 27)
a.wording("indexing names", "indexing values", 1)
assert a.claim[0] == (19, 20, 24, 23, 27, 32)
a = holder("get_mut_param_967", 4, 5, "w[1]", "*w", "r", 8)
a.wording("mutable reference into w", "immutable reference into w", 1)
a = holder("copy_part_borrow_value_1233", 6, 9, "v[0]", "v", "e", 12)
a.wording("reference into v", "reference into w", 1)


def copy(file, owner, res, key, i, n):
    a = trial(file, owner, res, res, key)
    b = a.b
    assert a.claim[0] == (res, i, n)
    a.detach(1)
    a.wording("*" + key, key, 1)
    a.reject([(a.d.hir, "initializer", [])], "no binding initializer")
    a.change(n, "place", dict(b.events[n]["place"], projection=["deref"]))
    a.change(n, "copy_type", False)
    a.change(i, "type", "bool")
    a.change(i, "op", "Cast")
    old = only(x for x in a.raw["events"] if x == b.events[res])
    v = b.v[old["place"]["local"]]
    a.reject([(old, "type", old["type"].replace("i32", "bool")),
              (v, "ty", v["ty"].replace("i32", "bool"))], "wrong referent")


copy("approx_element_ref_689", 3, 36, "slots[0]", 40, 41)
copy("read_through_element_ref", 6, 74, "boxes[0]", 78, 79)
summary()
