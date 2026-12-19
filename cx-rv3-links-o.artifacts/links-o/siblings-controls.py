"""A withheld proof kept only when every rival sibling is stated by other words.

The rule depends on the other rules' outcomes, so each trial runs the
complete Body.prove. Every mutation must leave the event open.
Usage from the worktree: PYTHONPATH=$A:$O/links-o python3 $O/links-o/siblings-controls.py TAG
"""
from observe_case import Trial, replace, summary


def everything(b):
    b.prove()


def test(name, owner, index, why):
    a = Trial(everything, name, owner, index, expect=why + ", rival siblings stated separately")
    a.detach(0)
    pos = a.claim[1][0][0]
    a.reject([(a.d.marks, pos, replace(a.d.marks[pos], role="call"))], "role")
    return a


def rival_words(a, target, old, new):
    """Damage the rival's own departure sentence on its separate mark."""
    m = a.d.marks[target]
    words = [w.replace(old, new) for w in m.words]
    assert words != list(m.words)
    a.reject([(a.d.marks, target, replace(m, words=words))], "rival sentence")


# Fall-through end of i beside the end at a written break (rival 53, mark 674).
a = test("borrow_ends_at_condition_exit_1525", 9, 55, "lexical end on each arrival")
a.wording("On this path, i", "i")
a.wording(", i ", ", x ")
rival_words(a, 674, "x3.is_empty()", "x4.is_empty()")
rival_words(a, 674, "i goes out of scope", "i is borrowed")
a.reject([(a.d.hir, "jump", [])], "no written break")

# Fall-through drop of copy beside the retained drop at a written break.
a = test("for_break_drops", 3, 85, "drop whole")
a.wording("On this path, copy", "copy")
a.wording("esource", "eference")
rival_words(a, 58, "copy.is_empty()", "copy.len()")
a.reject([(a.d.hir, "jump", [])], "no written break")

# Fall-through drop of s beside the retained drop at a written continue.
a = test("for_iterator_continue_outer", 3, 134, "drop whole")
a.wording("On this path, s", "s")
rival_words(a, 90, 's == "a"', 's == "b"')
a.reject([(a.d.hir, "jump", [])], "no written continue")

# Scope end of s beside the scope end at a written break.
a = test("for_iterator_break_outer", 3, 135, "lexical end on each arrival")
rival_words(a, 63, 's == "a"', 's == "b"')
a.reject([(a.d.hir, "jump", [])], "no written break")
summary()
