"""A loan ending on the only edge out of a goto terminator.

Usage from the worktree: PYTHONPATH=$A:$O/links-o python3 $O/links-o/gotos-controls.py TAG
"""
from observe_case import Trial, replace, summary
from rv3_borrows import loan_key
from rv3_link_o_gotos import run

WHY = "loan ends on the only edge of a goto"


def issue(a):
    end = a.b.events[a.index]
    return [i for i in a.b.kind["Borrow"] + a.b.kind["Reservation"] if loan_key(a.b.events[i]) == loan_key(end)][0]


def common(a, at, other_block):
    a.detach(0)
    a.change(a.index, "successor", [other_block, 0])
    a.change(a.index, "successor", [a.b.events[a.index]["successor"][0], 1])
    at = next(e["at"] for e in a.raw["events"] if e.get("at") and e["at"] != a.b.events[a.index]["at"])
    a.change(a.index, "at", at)
    loan = a.b.events[a.index]["loan"]
    a.change(a.index, "loan", 1 if loan == 0 else 0)
    a.change(a.index, "imaginary", True)
    i = issue(a)
    a.change(i, "kind", "Mut" if a.b.events[i]["kind"] == "Shared" else "Shared")
    a.change(i, "loan", 1 if loan == 0 else 0)
    pos = a.claim[1][0][0]
    a.reject([(a.d.marks, pos, replace(a.d.marks[pos], role="call"))], "role")
    a.reject([(a.d.marks, pos, replace(a.d.marks[pos], line=a.d.marks[pos].line + 1))], "row")


# Entering a match arm: holder suffix and arm prefix.
a = Trial(run, "arm_binding_value_1327", 7, 18, expect=WHY)
common(a, [2, 1], 4)
a.wording("immutable borrow of s2", "mutable borrow of s2")
a.wording("borrow of s2 created", "borrow of s3 created")
a.wording("created for d2 ends", "created for d3 ends")
a.wording(" created for d2 ends", " ends")
a.wording("In the Some arm", "In the None arm")
a.wording("In the Some arm", "After the loop")
a.wording("created for d2 ends", "created for d2 starts")

# The else branch of an if, plain suffix.
a = Trial(run, "arm_join_boundaries_1966", 9, 24, expect=WHY)
common(a, [4, 9], 6)
a.wording("In the else branch", "In the then branch")
a.wording("borrow of value", "borrow of valve")
a.wording("borrow of value ends", "borrow of value created for x ends")

# A field place through self, after a loop body.
a = Trial(run, "boxed_closure_borrow_1104", 10, 37, expect=WHY)
common(a, [3, 3], 5)
a.wording("borrow of self.n", "borrow of self.m")
a.wording("borrow of self.n", "borrow of n")
a.wording("immutable borrow", "mutable borrow")
a.wording("The immutable borrow of self.n ends", "In the Some arm, the immutable borrow of self.n ends")

# The early-exit path of ?.
a = Trial(run, "known_bugs/1715_nested_downgrade", 7, 58, expect=WHY)
common(a, [7, 1], 8)
a.wording("When ? takes the early exit", "When ? continues")
a.wording("mutable borrow of out", "immutable borrow of out")
summary()
