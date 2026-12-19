"""Exact source, aggregate input, field and binding at pattern extractions."""
from observe_case import Trial, only, replace, summary
from rv3_link_patterns import patterns
from rv3_transfers import payload


def check(file, body, index, marker, corrupt, *, ctor=False):
    a = Trial(patterns, file, body, index)
    take, stage, into, out, store = a.claim[0]
    mid = only(a.b.peers(a.b.events[into]["at"], "Assignment"))
    assert a.b.placements[only(a.b.reasons[index])]["via"] == [mid]
    a.detach(0)
    a.detach(2)
    a.wording(marker, corrupt, 3)
    a.wording("moved from", "copied from", 2)
    a.wording("into a temporary", "into the result", 1)
    for n in take, into, out:
        a.change(n, "copy_type", True)
        a.change(n, "move_out", [])
        a.change(n, "ordinal", 99)
    a.change(stage, "op", "Ref")
    a.change(stage, "type", "usize")
    a.change(mid, "op", "Use")
    a.change(store, "op", "Ref")
    a.change(store, "type", "usize")
    a.change(out, "place", dict(a.b.events[out]["place"], projection=[]))
    a.change(take, "place", dict(a.b.events[take]["place"], projection=[dict(field=0)]))
    a.reject([(a.d.hir, "use", [])], "no use")
    a.reject([(a.d.hir, "application" if ctor else "product_expr", [])], "no constructor")
    a.reject([(a.d.hir, "argument" if ctor else "member_expr", [])], "no component")
    dst = a.b.v[a.b.events[store]["place"]["local"]]
    a.reject([(dst, "pattern", dict(dst["pattern"], span=[0, 1]))], "no pattern")
    a.reject([(dst, "user", False)], "not a user binding")
    a.reject([(a.b.events[mid]["aggregate"], "arity", 7)], "arity")
    block = a.b.blocks[a.b.events[mid]["at"][0]]
    a.reject([(block, "targets", [*block["targets"], [0, 0]])], "alternative exit")
    return a, mid


def variant(a, mid):
    out = a.claim[0][3]
    case, _, v, _, _ = payload(a.b, out)
    agg = a.b.events[mid]["aggregate"]
    a.reject([(agg, "variant", 1 - agg["variant"])], "other variant")
    a.reject([(agg, "name", "Other")], "constructor")
    a.reject([(v, "name", "Other")], "discriminant name")
    a.reject([(v, "parts", [])], "wrong payload")
    a.reject([(a.b.blocks[case[2]], "tested", None)], "no test")
    a.change(case[-1], "input", dict(local=0, projection=[]))


a, mid = check("anonymous_copy_source", 3, 1, "String in a temporary", "String in another", ctor=True)
variant(a, mid)
assert a.claim[0] == (2, 1, 4, 10, 9) and not a.b.reasons[mid]
a.wording("moved", "copied", 0)
a.wording("x", "y", 1)
a, mid = check("ctor_scrutinee_807", 14, 24, "Ok part", "Err part", ctor=True)
variant(a, mid)
assert not a.b.reasons[9]
a, mid = check("match_on_temporary_variants", 4, 2, "Some arm", "None arm", ctor=True)
variant(a, mid)
a, mid = check("ctor_let_950", 11, 4, "first field", "second field", ctor=True)
a.reject([(a.d.hir, "initializer", [])], "wrong initializer")
a, mid = check("ctor_let_950", 12, 12, "first field", "second field", ctor=True)
a.detach(3)
a.change(12, "place", dict(local=4, projection=[dict(field=1)]))
a.reject([(a.b.events[mid]["aggregate"], "fields", ["1", "0"])], "swapped fields")
a, mid = check("value_not_resource_1163", 14, 3, "field a", "field b")
a, mid = check("plain_struct_fields_move_1284", 10, 2, "first field", "second field")
a, mid = check("edition2024/dead_else_987", 5, 8, "first field", "second field")
a.detach(3)
a.detach(4)
a.wording("moved out", "remains", 4)
a.reject([(a.d.hir, "test", [])], "wrong let test")
a.reject([(a.d.marks, 130, replace(a.d.marks[130], role="dot"))], "no arrow")
summary()
