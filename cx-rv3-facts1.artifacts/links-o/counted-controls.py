"""Several loans of one lender ending on one edge, matched to as many sentences.

Usage from the worktree: PYTHONPATH=$A:$O/links-o python3 $O/links-o/counted-controls.py TAG
"""
from observe_case import Trial, replace, summary
from rv3_link_o_counted import run

WHY = "counted loan ends of one lender on one edge"


def everything(b):
    b.prove()


def drop_sentence(a, k):
    """Remove the k-th sentence of both styles from the cited mark."""
    from rv3_words import clauses
    pos = a.claim[1][0][0]
    m = a.d.marks[pos]
    words = []
    for style in (0, 1):
        parts = clauses(m.words[style])
        del parts[k]
        words.append(" ".join(parts))
    a.reject([(a.d.marks, pos, replace(m, words=words))], "one sentence fewer")


# Three loans of s8 end on one edge; the dot states three identical ends.
a = Trial(run, "borrow_through_aggregate_1340", 52, 455, expect=WHY)
a.detach(0)
a.wording("immutable borrow of s8", "mutable borrow of s8")
a.wording("borrow of s8", "borrow of s7")
for k in range(3):
    drop_sentence(a, k)
a.change(457, "successor", [31, 0])
a.change(456, "loan", 14)
a.change(455, "imaginary", True)
pos = a.claim[1][0][0]
a.reject([(a.d.marks, pos, replace(a.d.marks[pos], role="call"))], "role")

# Two ends named by their holders, the third plain (needs the other rules).
a = Trial(everything, "alias_d_other", 5, 99, expect=WHY)
a.detach(0)
drop_sentence(a, 2)
a.wording("borrow of b ends", "borrow of b2 ends")
a.wording("immutable borrow of b", "mutable borrow of b")
a.change(99, "successor", [8, 0])
a.change(99, "loan", 1)

# A formatting call: one end stated elsewhere, the other by the second copy.
a = Trial(everything, "alias_d_later", 9, 117, expect=WHY)
a.detach(0)
drop_sentence(a, 1)
a.change(117, "successor", [6, 5])
summary()
