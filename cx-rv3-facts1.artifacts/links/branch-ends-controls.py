"""Require one particular Rust loan and its real outgoing edge."""
from observe_case import Trial, summary
from rv3_link_branch_ends import branch_ends, edges, switch


def trial(file, owner, n):
    x = Trial(branch_ends, file, owner, n)
    b = x.b
    e = b.events[n]
    assert x.claim[0] == (n,)
    i, a, read, definition, *_ = b.placements[b.reasons[n][0]]["via"]
    q = b.events[i]
    num = q["loan"]
    assert e["loan"] == num
    x.detach(0)
    if len(b.raw["loans"]) > 1:
        x.change(i, "loan", (num + 1) % len(b.raw["loans"]))
        x.change(n, "loan", (num + 1) % len(b.raw["loans"]))
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(a, "op", "Cast")
    x.change(a, "type", "bool")
    x.change(n, "imaginary", True)
    x.change(n, "place", dict(local=0, projection=[]))
    x.reject([(b.raw["loans"][num], "kind", "fake")], "wrong BorrowSet member")
    exits = b.raw["region_exits"]
    x.reject([(b.raw, "region_exits", [u for u in exits if u != [e["successor"], num]])], "missing NLL exit")
    edge = list(edges(b, q["at"])[0])
    x.reject([(b.raw, "region_exits", exits + [[edge, num]])], "region already ended")
    k = e["at"][0]
    block = b.blocks[k]
    x.reject([(block, "targets", [p for p in block["targets"] if p != e["successor"]])], "not a real edge")
    if switch(b, n):
        x.reject([(block, "tested", dict(local=0, projection=[]))], "tested different slot")
        x.reject([(block, "switch", [])], "no selection")
        x.change(read, "op", "Use")
        x.change(read, "ordinal", 1)
        x.change(definition, "type", "u32")
    else:
        x.reject([(b.d.hir, "cycle", [])], "no loop")
        x.reject([(b.blocks[b.events[definition]["at"][0]], "lang", None)], "not Iterator::next")
        x.change(read, "op", "Use")
    return x


def opposite(x, n, dest, next_end):
    b = x.b
    num = b.events[n]["loan"]
    x.reject([(b.raw, "region_exits", b.raw["region_exits"] + [[[dest, 0], num]])],
             "loan also ends on opposite edge")
    x.change(n, "successor", [dest, 0])
    x.change(next_end, "imaginary", True)


f = "aggregate_hold_end_1941"
a = trial(f, 14, 16)
a.wording("flag is true", "flag is false")
a.wording("created for rb", "created for ra")
a.reject([(a.b.blocks[3], "switch", [["1", 6]])], "opposite truth value")
a = trial(f, 14, 18)
a.wording("else branch", "then branch")
a.wording("borrow of a", "borrow of b")
a = trial("borrow_ends_at_condition_exit_1525", 9, 50)
a.wording("x3.is_empty()", "x4.is_empty()")
a = trial("holder_tuple_literal_1459", 6, 15)
a.wording("None arm", "Some arm")
a.reject([(a.d.hir, "failure", [])], "missing let-else failure")
a = trial("arm_binding_value_1327", 9, 26)
a.wording("Some then None", "None then Some")
a = trial("arm_binding_value_1327", 8, 13)
a.wording("for None", "for Some")
a.wording("continues for Some", "continues for None")
a.wording("mutable borrow", "shared borrow")
a.change(11, "variants", [])
opposite(a, 13, 4, 75)
a = trial("coerced_reborrow_end_1369", 11, 10)
a.wording("ends when b is true", "ends when b is false")
a.wording("continues when b is false", "continues when b is true")
a.change(8, "type", "i32")
a.reject([(a.d.hir, "use", [])], "different Boolean binding")
opposite(a, 10, 4, 75)
a = trial("coerced_reborrow_end_1369", 11, 12)
a.wording("ends when b is false", "ends when b is true")
a = trial("adapter_loops_on_mut_1066", 8, 80)
a.wording("After the loop", "Before the loop")
a.wording("self.a", "self.b")
a.change(3, "fields", ["b"])
a = trial("alias_d_repeat", 9, 26)
a.wording("created for x", "created for y")
summary()
