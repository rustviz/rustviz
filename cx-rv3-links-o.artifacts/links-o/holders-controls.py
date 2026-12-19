"""Loan ends named by the holder reached through a scratch local.

Usage from the worktree: PYTHONPATH=$A:$O/links-o python3 $O/links-o/holders-controls.py TAG
"""
from observe_case import Trial, replace, summary
from rv3_link_o_holders import run

WHY = "loan end named by its holder"


def test(name, owner, index):
    a = Trial(run, name, owner, index, expect=WHY)
    a.detach(0)
    pos = a.claim[1][0][0]
    a.reject([(a.d.marks, pos, replace(a.d.marks[pos], role="call"))], "role")
    return a


def both(a, pairs, why):
    """Edit Explain and Brief of the cited mark with style-specific text."""
    pos = a.claim[1][0][0]
    m = a.d.marks[pos]
    words = list(m.words)
    for style, (old, new) in enumerate(pairs):
        assert old in words[style], (old, words[style])
        words[style] = words[style].replace(old, new)
    a.reject([(a.d.marks, pos, replace(m, words=words))], why)


# Tuple slot: (&a, &b) assigned to pair; a's loan ends at the next use of pair.
a = test("aggregate_hold_end_1941", 5, 25)
a.wording("created for pair.0", "created for pair.1")
a.wording("created for pair.0", "created for pair")
a.wording("created for pair.0", "moved for pair.0")
a.wording("immutable borrow of a", "mutable borrow of a")
both(a, [("ends here.", "ends when read returns."), ("ends.", "ends on return from read.")], "tail")
a.change(9, "ordinal", 1)
a.change(8, "op", "Use")
a.change(25, "loan", 1)
a.change(25, "successor", [4, 0])
a.change(4, "store", dict(local=5, projection=[]))
a.change(8, "aggregate", dict(a.b.events[8]["aggregate"], kind="array"))
a.change(8, "place", dict(local=3, projection=[{"field": 0}]))
a.reject([(a.d.columns, h, "pair.2") for h, t in a.d.columns.items() if t == "pair.0"],
         "holder column not drawn")

# The same with a call-return tail (b's loan for pair.1 ends when read returns).
a = test("aggregate_hold_end_1941", 5, 28)
both(a, [("when read returns", "here"), (" on return from read", "")], "tail")
a.wording("created for pair.1", "created for pair.0")
a.change(10, "ordinal", 0)

# IndexMut: &mut v[0] reborrowed into e.
a = test("element_box_field_borrow_1176", 7, 256)
a.wording("used for e", "used for v")
a.wording("mutable borrow of v", "immutable borrow of v")
a.change(241, "callee", "std::ops::Index::index")
a.change(242, "ordinal", 2)
a.change(244, "kind", "Shared")
a.change(244, "store", dict(local=66, projection=[{"field": 0}]))
a.change(239, "kind", "Shared")
a.change(256, "successor", [34, 0])
a.reject([(a.b.blocks[31], "callee", "std::ops::Index::index")], "index call identity")

# Index result reborrowed into first, end at the formatting call return.
a = test("crfix2_iter_chain_holder", 3, 104)
a.wording("used for first", "used for total")
both(a, [("when the call in println! returns", "when first returns"), ("on return in println!", "on return from first")], "tail")
a.change(41, "kind", "Mut { kind: Default }")
summary()
