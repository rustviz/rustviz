"""The explicit reference and its reborrow must supply one proven call slot."""
from observe_case import Trial, only, replace, summary
from rv3_link_address import address_chain, address_inputs


def trial(name, body, index, issue, pos, source, other):
    a = Trial(address_inputs, name, body, index)
    c, slot, steps = address_chain(a.b, issue)
    i, stage, child, out, move = steps
    assert slot == pos and steps == a.claim[0]
    a.wording(source, other)
    e = a.b.events[i]
    item = a.raw["loans"][e["loan"]]
    a.reject([(item, "at", [0, 9999])], "issue point")
    a.reject([(item, "store", dict(local=0, projection=[]))], "loan destination")
    a.reject([(item, "place", dict(local=0, projection=[]))], "loan source")
    a.change(stage, "op", "Use")
    a.change(stage, "type", "&'?391 u8")
    a.change(child, "place", dict(local=e["place"]["local"], projection=["deref"]))
    a.change(child, "kind", "Mut { kind: Default }")
    a.change(child, "store", e["store"])
    a.change(out, "op", "Use")
    a.change(out, "auto_ref", False)
    a.change(move, "copy_type", False)
    a.change(move, "move_out", [])
    a.change(move, "ordinal", 0)
    a.change(c.result, "callee", "different")
    a.reject([(c.block["arguments"][slot - 1], "span", [0, 1])], "MIR argument span")
    a.reject([(a.d.hir, "argument", [])], "missing argument")
    a.reject([(a.d.hir, "address", [])], "no explicit address")
    a.reject([(a.d.hir, "use", [])], "missing HIR use")
    a.reject([(a.d.hir, "application", [])], "missing HIR call")
    a.reject([(a.b.v[e["store"]["local"]], "user", True)], "not a temporary")
    return a


a = trial("repoint_review", 6, 15, 15, 1, "&a", "&b")
assert a.claim[1] == [(440, [0, 1], [0, 1])]
assert a.b.reasons[16] == a.b.reasons[15]
assert all(a.b.rows[n]["rule"] == "C8" and not a.b.reasons[n] for n in (17, 21, 32))
a.detach(0)
a.wording("a in pick", "b in pick", 0)
a.wording("pick", "read", 0)
a.reject([(a.d.marks, 440, replace(a.d.marks[440], role="line"))], "role")
a.reject([(a.d.marks, 440, replace(a.d.marks[440], endpoints=("other", None)))], "endpoint")
a.reject([(a.d.bodies[4]["vars"][1], "immutable_ref", False)], "formal mutability")
a.reject([(a.d.bodies[4]["vars"][1]["names"][0], "name", "b")], "formal name")
a.reject([(a.d.bodies[4]["vars"][1], "ty", "&str")], "formal type")
a.reject([(a.raw["inferred"], "11", "bb4[7]}")], "region misses call")
a = trial("repoint_review", 6, 23, 22, 2, "&b", "&a")
assert a.claim[1] == [(441, [0, 1], [0, 1])] and a.b.reasons[22]
a.detach(0)
a.change(33, "ordinal", 1)
a = trial("alias_d_other", 5, 21, 21, 3, "src in store_second", "dst in store_second")
a = trial("alias_d_tie", 9, 27, 27, 1, "s.len() > 1", "s.len() > 2")
a.equivalent(0, "a in longest", "b in longest")
a = trial("alias_d_replace", 8, 19, 19, 2, "2 of replace", "1 of replace")
a = trial("edition2024/rv3_1969_00016", 19, 195, 195, 1, "a in longest", "b in longest")
assert a.claim[1] == [(238, [2, 1], [2, 1])]
assert a.b.conclusions[only(a.b.reasons[202])][1] == [(238, [4, 1], [4, 1])]
a.equivalent(0, "a in longest", "b in longest")
a = trial("combos/struct_update_forbidden_on_drop_struct_even_for_copy_fields",
          9, 14, 4, 1, "old in clone_with_name", "new in clone_with_name")
a.reject([(a.b.blocks[2], "targets", [*a.b.blocks[2]["targets"], [0, 0]])], "other argument exits early")
summary()
