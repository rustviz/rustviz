"""A formatter input and a reference through a field have separate NLL proofs."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_call_ends import call_ends


def trial(name, owner, n):
    x = Trial(call_ends, name, owner, n)
    b = x.b
    end = b.events[n]
    assert x.claim[0] == (n,)
    i, a, *chain, result = b.placements[b.reasons[n][0]]["via"]
    q = b.events[i]
    x.detach(0)
    nr = x.claim[1][0][0]
    dot = x.d.marks[nr]
    x.reject([(x.d.marks, nr, replace(dot, role="fn"))], "role")
    x.reject([(x.d.marks, nr, replace(dot, endpoints=(dot.handle, dot.handle)))], "endpoints")
    x.change(a, "type", "bool")
    x.change(a, "op", "Use")
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(result, "callee", "another::call")
    x.change(result, "successor", q["at"])
    block = b.blocks[end["at"][0]]
    x.reject([(block, "targets", [pt for pt in block["targets"] if pt != end["successor"]])],
             "absent normal return")
    x.reject([(b.blocks[end["successor"][0]], "real", False)], "imaginary successor")
    regions = b.raw["indexed" if chain else "inferred"]
    key = str(q["region"])
    x.reject([(regions, key, regions[key] + ", bb%d[%d]" % tuple(end["successor"]))],
             "region extends past call")
    x.reject([(regions, key, "bb%d[%d]}" % tuple(q["at"]))], "region misses call")
    if not chain:
        assert end["loan"] is None
        x.reject([(x.d.hir, "use", [])], "no source use")
        x.change(i, "fields", ["other"])
        return x
    assert end["loan"] is not None
    x.wording("for formatting ends", "for storing ends")
    x.change(n, "imaginary", True)
    x.reject([(b.site(i), "lowering", [])], "no format lowering")
    x.reject([(b.raw, "region_exits", [u for u in b.raw["region_exits"]
                                       if u != [end["successor"], end["loan"]]])], "missing exit")
    first, pack, element, ref, arg, trait, sent, array, borrow, data, child, temp, send, made, last = chain
    for j in first, sent, arg, send, last:
        x.change(j, "ordinal", 12)
        x.change(j, "move_out", [])
    for j in first, trait, made:
        x.reject([(b.site(j), "macros", [])], "different expansion")
    for j in element, borrow, child:
        x.change(j, "place", dict(local=0, projection=[]))
    for j in ref, data, temp:
        x.change(j, "op", "Cast")
    for j in trait, made:
        x.change(j, "callee", "wrong")
    for j in pack, array:
        x.change(j, "aggregate", dict(b.events[j]["aggregate"], kind="struct"))
    return x


file = "aggregate_hold_end_1941"
x = trial(file, 5, 14)
x.wording("copy.0", "copy.1")
x.wording("read", "write")
x = trial(file, 11, 23)
x.wording("copy.first", "copy.second")
x = trial(file, 12, 64)
x.wording("copy.1.0", "copy.1.1")
x = trial("double_deref_receiver_952", 12, 2)
x.wording("**d", "*d")
x = trial("field_through_box_2025", 9, 4)
x.wording("created for l", "created for h")
x = trial("combos/ref_in_struct_borrows_through_option_box_deref", 8, 16)
x.wording("Some arm", "None arm")
x = trial("fubatch2_two_slot_tuple_reborrow", 3, 11)
x.wording("slots.0", "slots.1")
x = trial("advanced_deref3", 3, 15)
x.wording("println!", "eprintln!")
file = "aggregate_operand_loans_1657"
x = trial(file, 31, 131)
x.wording("borrow of b", "borrow of c")
x = trial(file, 20, 85)
x.wording("borrow of *r", "borrow of r")
x = trial("copy_part_borrow_value_1233", 6, 96)
x.wording("println!", "print!")
x = trial("edition2024/match_if_let_guard_moves_247", 3, 65)
x.wording("a.len() > 3", "a.len() > 4")
summary()
