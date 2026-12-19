"""A loan ending on both outcomes of one two-way branch, stated once.

Usage from the worktree: PYTHONPATH=$A:$O/links-o python3 $O/links-o/bothpaths-controls.py TAG
"""
from observe_case import Trial, replace, summary
from rv3_borrows import loan_key
from rv3_link_o_bothpaths import run

WHY = "loan ends on both outcomes of one branch"


def common(a):
    a.detach(0)
    ev = a.b.events
    cut, other = sorted(a.claim[0], key=lambda n: not a.b.blocks[ev[n]["at"][0]].get("switch"))
    inner_block = ev[cut]["successor"][0]
    # the switch end must be the switch's own edge, to one of its two targets
    a.change(cut, "successor", [ev[cut]["successor"][0], 1])
    # the cut on the other outcome: the inner end is then reached through the cut's own target
    from rv3_boundaries import edges
    a.change(cut, "successor", [list(t) for t in edges(a.b, ev[cut]["at"]) if list(t) != ev[cut]["successor"]][0])
    a.change(cut, "at", next(e["at"] for e in a.raw["events"] if e.get("at") and e["at"] != ev[cut]["at"]))
    # the other end must be an exact edge inside the other outcome
    a.change(other, "successor", [ev[other]["at"][0], ev[other]["at"][1] + 2])
    a.change(other, "successor", [inner_block, 0])
    a.change(other, "imaginary", True)
    loan = ev[other]["loan"]
    i = [i for i in a.b.kind["Borrow"] + a.b.kind["Reservation"] if loan_key(ev[i]) == loan_key(ev[cut])][0]
    # Keep the raw end edges but damage the Ref, NLL or SwitchInt.
    q = ev[i]
    a.change(i, "region", 999999)
    a.change(i, "store", {"local": 0, "projection": []})
    a.reject([(a.raw["indexed"], str(q["region"]), "")], "region missing")
    a.reject([(a.raw, "region_exits", [x for x in a.raw["region_exits"]
                                       if x != [ev[other]["successor"], loan]])], "later exit removed")
    switch = a.raw["blocks"][ev[cut]["at"][0]]
    a.reject([(switch, "tested", {"local": 0, "projection": []})], "wrong discr")
    take, = [p for p in switch["targets"] if p != ev[cut]["successor"]]
    bb = a.raw["blocks"][take[0]]
    a.reject([(bb, "targets", bb["targets"] + [ev[cut]["successor"]])], "bypass later end")
    a.reject([(bb, "targets", [take])], "cycle in other arm")
    a.change(i, "kind", "Mut" if ev[i]["kind"] == "Shared" else "Shared")
    if len({e["loan"] for e in ev if e.get("loan") is not None}) > 1:
        a.change(other, "loan", 1 if loan == 0 else 0)
        a.change(i, "loan", 1 if loan == 0 else 0)
    pos = a.claim[1][0][0]
    a.reject([(a.d.marks, pos, replace(a.d.marks[pos], role="call"))], "role")
    a.reject([(a.d.marks, pos, replace(a.d.marks[pos], line=a.d.marks[pos].line + 1))], "row")


# One-line if: the skip edge and the end inside the branch.
a = Trial(run, "same_line_borrows_1529", 9, 27, expect=WHY)
common(a)
a.wording(" on both paths.", ".")
a.wording("The immutable borrow of v ends", "On this path, the immutable borrow of v ends")
a.wording("on both paths", "on one path")
a.wording("immutable borrow of v ends", "mutable borrow of v ends")
a.wording("borrow of v ends", "borrow of w ends")
a.wording("The immutable borrow of v ends", "In the else branch, the immutable borrow of v ends")

# An else-if chain on one row.
a = Trial(run, "one_line_else_if_rows_1426", 3, 40, expect=WHY)
common(a)
a.wording("borrow of v1 ends", "borrow of v2 ends")
a.wording("borrow of v1 ends", "borrow of v1 created for x ends")
a.wording(" on both paths.", " when the call returns.")
summary()
