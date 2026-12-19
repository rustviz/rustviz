"""Read each field of the outer closure construction independently."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_captures import captures, forwarded
from rv3_link_environments import creation, environments, selected


def read(b):
    captures(b)
    environments(b)


def trial(file, owner, n):
    x = Trial(read, file, owner, n)
    b = x.b
    e = b.events[n]
    i = only(b.peers(e["at"], "Assignment"))
    child, fields = creation(b, i)
    pos = e["ordinal"]
    assert fields[pos] == n and x.claim[2].startswith("closure field captured")
    f, steps = selected(b, i, child, pos, n)
    for j, (target, *_) in enumerate(x.claim[1]):
        x.detach(j)
        m = x.d.marks[target]
        x.reject([(x.d.marks, target, replace(m, role="line"))], "mark role")
        if m.role == "arrow":
            for side in (0, 1):
                labels = list(m.symbols)
                labels[side] = "other"
                x.reject([(x.d.marks, target, replace(m, symbols=tuple(labels)))], "arrow label")
    x.change(i, "op", "Use")
    agg = b.events[i]["aggregate"]
    x.change(i, "aggregate", dict(agg, owner=99999))
    x.change(i, "aggregate", dict(agg, arity=agg["arity"] + 1))
    x.change(i, "type", "()")
    x.change(n, "ordinal", len(fields))
    x.change(n, "copy_type", not e["copy_type"])
    x.change(n, "place", dict(local=0, projection=[]))
    x.change(n, "type", "()")
    if e["k"] == "Move":
        x.change(n, "move_out", [])
    x.reject([(child["vars"][1], "names", [])], "no receiver debug field")
    x.reject([(child["vars"][1], "ty", "()")], "wrong closure receiver")
    x.reject([(x.d.hir, "closure", [])], "no source expression")
    x.reject([(x.d.hir, "use", [])], "no captured use")
    if f.by_ref:
        issue, stage, _ = steps
        p = b.events[issue]
        x.change(stage, "op", "Cast")
        x.change(issue, "kind", "Mut { kind: TwoPhaseBorrow }")
        x.change(issue, "store", dict(local=0, projection=[]))
        x.change(issue, "place", dict(local=f.binding.local, projection=[] if f.through else ["deref"]))
        if p["loan"] is not None:
            x.change(issue, "loan", len(b.raw["loans"]))
        regions = b.raw["indexed" if p["loan"] is not None else "inferred"]
        x.reject([(regions, str(p["region"]), "")], "no loan at capture")
    if route := forwarded(b, i):
        c, sent = route
        x.change(sent, "ordinal", len(c.args) + 10)
        x.change(sent, "move_out", [])
        x.change(c.result, "callee", "wrong")
        arg = c.argument(b.events[sent]["ordinal"] - 1)
        x.reject([(x.d.hir, "argument", [h for h in x.d.hir["argument"] if h != arg])],
                 "no written argument")
    return x


x = trial("alias_d_slot_capture", 5, 53)
x.wording("*m", "m")
x = trial("borrow_wording_review_1909", 40, 494)
x.wording("*p", "p")
assert not x.b.reasons[493] and not x.b.reasons[496]
x = trial("known_bugs/1627_closure_unique_capture", 5, 22)
x.wording("unique immutable borrow", "mutable borrow")
x.wording("apply", "keep")
x = trial("rv3_issues/1716_closure_unique_capture_of_struct", 3, 11)
x.wording("unique", "shared")
x = trial("loan_returned_in_one_arm_1417", 3, 6)
x.wording("*b", "b")
arm = "closure_capture_arm_tail_1523"
x = trial(arm, 3, 8)
x.wording("flag is true", "flag is false")
x.wording("a mutable", "an immutable")
trial(arm, 7, 7).wording("0 arm", "1 arm")
drop = "closure_capture_drops_1148"
x = trial(drop, 5, 4)
x.wording("Move", "Copy", 0)
x.wording("moved", "copied", 1)
x = trial(drop, 7, 6)
x.wording("c is true", "c is false", 1)
x.wording("c is true", "c is false", 0)
trial("bkfix3_review", 15, 27).wording("map", "run", 0)
trial("bkfix3_review", 27, 2).wording("until", "after", 1)
x = trial("boxed_closure_borrow_1104", 18, 11)
x.wording("*r", "r")
x.wording("immutably", "mutably")
held = "known_bugs/1689_kept_field_loans"
trial(held, 45, 9).wording("requires mut", "needs no mut")
trial(held, 23, 4).wording("closure_may_go_unused::ignore", "another::ignore")
x = trial("closure_arg_move_captures", 9, 10)
x.wording("Copy from n", "Copy from v")
x.wording("requires a 'static closure", "requires a mutable closure")
assert x.b.reasons[9] and 9 not in x.claim[0]
trial(held, 69, 79).wording("shared_pair", "pass")
trial("known_bugs/1627_closure_captures_review", 10, 47).wording("Copy from k", "Move from k")
trial("combos/closure_panic_inside_fnonce_drops_remaining_captures", 8, 5).wording("boom to", "a to")
summary()
