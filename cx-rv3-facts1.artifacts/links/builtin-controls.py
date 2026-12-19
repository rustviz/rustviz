"""Break the index, base, bounds check, selected projection and each call cut."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_calls import call
from rv3_link_builtin import builtin, operands


def exercise(f, o, n):
    x = Trial(builtin, f, o, n)
    b = x.b
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    x.detach(0)
    for edit in (dict(role="title"), dict(end=m.line+1), dict(endpoints=(None, None))):
        x.reject([(x.d.marks, target, replace(m, **edit))], next(iter(edit)))
    x.wording("value behind the indexed element", "indexed element")
    x.wording("indexed element", "first field")
    i, a, *activate, moved, end = x.claim[0]
    q = b.events[i]
    p = q["place"]
    idx = p["projection"][0]["index"]
    check = only(b.pred[tuple(q["at"])])
    block = b.blocks[check[0]]
    args = operands(b, check, "Assert")
    test = b.definition(args[0])
    key = b.definition(args[2])
    read = operands(b, b.events[test]["at"], "Operator")[0]
    x.reject([(x.d.hir, "operation", [])], "missing HIR index")
    x.reject([(x.d.hir, "operation", x.d.hir["operation"]*2)], "two possible indices")
    x.reject([(x.d.hir, "use", [])], "unresolved base")
    x.reject([(x.d.hir, "literal", [])], "missing HIR key")
    x.reject([(block, "checked_targets", [])], "unconfirmed edge")
    x.reject([(block, "targets", [])], "missing success edge")
    x.reject([(b.site(test), "span", [0, 1])], "test at another span")
    x.reject([(b.site(key), "callsite", [0, 1])], "key from another expansion")
    x.reject([(b.v[p["local"]], "ty", "[&bool; 1024]")], "changed array")
    x.change(key, "constant", False)
    x.change(key, "usize", b.events[key]["usize"]+1)
    x.change(key, "type", "u32")
    x.change(test, "operator", "Ge")
    x.change(test, "usize", b.events[test]["usize"]+1)
    x.change(args[0], "move_out", [])
    x.change(args[2], "ordinal", 1)
    x.change(read, "place", q["store"])
    x.change(i, "place", dict(local=p["local"], projection=[dict(index=idx)]))
    x.change(i, "place", dict(local=p["local"], projection=[dict(index=0), "deref"]))
    x.change(i, "kind", "Fake")
    x.change(a, "auto_ref", False)
    x.change(a, "op", "Use")
    x.change(moved, "ordinal", 0)
    x.change(moved, "move_out", [])
    x.change(moved, "copy_type", not b.events[moved]["copy_type"])
    c = call(b, moved)
    x.reject([(c.block["arguments"][0], "span", [0, 1])], "receiver span")
    x.reject([(x.d.hir, "application", [])], "missing HIR call")
    x.change(c.result, "callee", "different")
    if activate:
        x.change(only(activate), "place", q["store"])
        x.reject([(b.raw["loans"][q["loan"]], "activate", q["at"])], "wrong activation")
    if q["loan"] is None:
        # These endpoints are reconstructed, so alter the generating region.
        k, pos = b.events[end]["successor"]
        reg = str(q["region"])
        info = x.raw["inferred"]
        x.reject([(info, reg, info[reg] + f" bb{k}[{pos}]")], "region survives the call")
        x.reject([(info, reg, "{}")], "empty inferred region")
    else:
        x.change(i, "region", 999999)
        x.change(end, "successor", [0, 0])
        x.reject([(x.raw, "region_exits", [])], "missing indexed exit")
    return x


array = "array_elem_mut_ref_1319"
exercise(array, 4, 15).wording("until", "after")
exercise(array, 5, 0).wording("push", "pop")
exercise(array, 6, 17).wording("takes", "other")
exercise(array, 8, 13).wording("len", "push")
exercise(array, 9, 21).wording("c is true", "c is false")
exercise(array, 11, 17)
exercise("array_moved_mut_params_one_end_1337", 5, 33).wording("f is true", "f is false")
exercise("array_of_mut_refs_1330", 5, 30)
exercise("p4_direct_holders", 22, 46).wording("read", "save")
exercise("p4_direct_holders", 22, 62)
exercise("take_array_ref_arg", 3, 7)
summary()
