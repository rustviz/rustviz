"""Follow a capture across the parent/closure boundary and test each link."""
from observe_case import Trial, only, replace, summary
from rv3_inventory import loc
from rv3_link_captured import captured, environment, receiver


def trial(file, owner, issue, old, new):
    a = Trial(captured, file, owner, issue)
    b = a.b
    f = only(x for x in environment(b) if receiver(b, x, issue))
    c, seq, behind = receiver(b, f, issue)
    assert a.claim[0] == seq
    a.detach(0)
    a.wording("Inside the closure", "Outside the closure", 0)
    a.wording(old, new, 0)
    a.wording("captured", "other", 0)
    target = a.claim[1][0][0]
    m = a.d.marks[target]
    a.reject([(a.d.marks, target, replace(m, endpoints=("other", None)))], "endpoint")
    a.reject([(a.d.marks, target, replace(m, role="arrow"))], "role")
    a.reject([(a.d.hir, "closure", [])], "no closure")
    a.reject([(a.d.hir, "use", [])], "no HIR access")
    a.reject([(a.d.hir, "application", [])], "no HIR method")
    a.reject([(a.d.hir, "argument", [])], "no HIR receiver")
    for span in ((f.binding.start, f.binding.stop), tuple(b.site(issue)["span"])):
        a.reject([(a.d.tokens, m.handle, a.d.tokens[m.handle] - {span})], "missing column token")
    a.reject([(b.v[1], "names", [])], "no captures in debug info")
    a.reject([(b.v[1], "ty", "&usize")], "wrong environment type")
    a.reject([(b.v[1], "arg", False)], "not a receiver")
    def original(n):
        return only(x for x in f.parent.raw["events"] if x == f.parent.events[n])

    op = original(f.creation)
    agg = op["aggregate"]
    a.reject([(agg, "arity", agg["arity"] + 1)], "arity")
    a.reject([(agg, "owner", 99999)], "another closure")
    arg = original(f.operand)
    a.reject([(arg, "ordinal", 9)], "wrong capture slot")
    a.reject([(arg, "type", "usize")], "capture type")
    a.reject([(arg, "place", dict(local=0, projection=[]))], "capture source")
    if f.by_ref:
        stage = f.parent.definition(f.operand)
        a.reject([(original(stage), "op", "Use")], "missing outer borrow")
        j = only(f.parent.peers(f.parent.events[stage]["at"], "Borrow"))
        parent = original(j)
        a.reject([(parent, "place", dict(local=0, projection=[]))], "other outer lender")
        regions = f.parent.raw["indexed" if parent["loan"] is not None else "inferred"]
        a.reject([(regions, str(parent["region"]), loc(parent["at"]) + "}")], "outer region misses capture")
    a.change(issue, "place", dict(local=1, projection=[dict(field=99)]))
    a.change(issue, "store", dict(local=0, projection=[]))
    a.change(seq[1], "op", "Use")
    a.change(seq[1], "auto_ref", False)
    a.change(seq[-2], "ordinal", 2)
    a.change(seq[-2], "move_out", [])
    a.change(c.result, "callee", "other")
    a.reject([(c.block, "method", False)], "free call")
    q = b.events[issue]
    region = a.raw["inferred" if q["loan"] is None else "indexed"]
    a.reject([(region, str(q["region"]), loc(q["at"]) + "}")], "inner region misses call")
    if q["loan"] is not None:
        a.change(seq[-1], "imaginary", True)
        edge = [b.events[seq[-1]]["successor"], q["loan"]]
        a.reject([(a.raw, "region_exits", [x for x in a.raw["region_exits"] if x != edge])], "wrong end")
    if q["k"] == "Reservation":
        a.reject([(a.raw["loans"][q["loan"]], "activate", [0, 999])], "activation")
        a.change(seq[2], "place", dict(local=0, projection=[]))
        a.wording("until", "after", 0)
    else:
        a.wording("ends", "starts", 0)
    return a


a = trial("bkfix3_review", 17, 4, "names", "other")
assert a.claim[0] == (4, 5, 7, 8)
a = trial("closure_borrow_mut", 4, 2, "push_str", "push")
assert a.claim[0] == (2, 3, 0, 11, 13)
a = trial("borrow_wording_review_1909", 42, 1, "set", "get")
assert a.b.events[1]["loan"] is None and not a.b.v[1]["ref"]
a = trial("closure_capture_through_ref", 4, 2, "*r", "r")
a = trial("closure_capture_drops_1148", 6, 2, "value behind the captured r", "captured *r")
a = trial("boxed_closure_borrow_1104", 19, 2, "*r", "r")
a = trial("closure_value_not_resource", 10, 2, "push(2)", "push(3)")
a = trial("combos/closure_captures_whole_array_even_when_indexing_one", 4, 2, "*first", "*second")
a = trial("edition2024/closure_keeps_param_borrow_1419", 8, 1, "value behind the captured r", "captured *r")
summary()
