# 133 · Where does the test read?

Join [117](117-tests.md) and 118 with the patterns of
[132](132-deref.md). Keep their source rules. In
[through](133/pointed_test.rs) it is possible to use `first`
again just before the match. The test itself prevents a later
use, even on the path which introduces no name.

## A · Evaluation before installation

For a scalar test look up the operand at the switch. For
a tag test let D be the last assignment in that block, S
its terminator. The [lowered check](../src/steps/lowered/flow/cases.rs)
requires an assignment of the discriminant of the inspected
place, with exactly one destination and one use of the private
integer. It also identifies the mentioned place, the preceding
statement and the source range shared with D. The inspected
place equals the mentioned place or adds one dereference.
These alternatives determine the access of [131](131-indirect.md),
including the spelling with an explicit star.

[Replay](../src/steps/replay/control.rs) now consumes D on
its own step. A named value supplies its current receipt,
a dereference requires the current receipt of the pointer,
and an anonymous call result must remain in its own place.
Replay puts the identity of the supplier in the private
integer's slot and requires the consuming move at S. Nothing
can replace either receipt between the two steps. The
ordinary table proof then gives exactly one pattern frame on
each selected edge. Its installations use that frame's
occurrences, even where the operand has the same spelling as
the test. In `through` the reborrow on the first arm is thus
strictly later than the first obstruction, and cannot
explain the loss on the other arm.

## B to D · Two dates

Keep the [pointer-use equation](131-indirect.md) on the
actual instruction graph. Always record the access at D.
For an ordinary default the test's last use can end the
loan just after D. For a full table, the verified impossible
suffix can demand that same pointer through S. A later use
or a demand departing at entrance takes precedence as in 131.
When no demand departs and the transition is just after S,
[require](../src/steps/replay/loans.rs) the actual load
supplying the switch. It must be on S for a scalar or on
its immediate predecessor for a full tag table.

The [witness reader](../src/steps/audit/witnesses/holders.rs)
checks pointer uses at mention and assignment, their adjacency
to S in this block and the absence of any use there. It uses
the unmodified instruction dates to recover the last use. It
derives a separate table of demand boundaries from the written
selectors and requires the two compiler points on the cited
transition. Changing the boundary to the other test's rule
fails even though the event number, issue, last use and
source span are all unchanged.

On this pin a discriminant read is shallow. The fields of
the value are reached and no pointer stored in one of the
fields is followed. For a read through a reference this
rule starts *after* its dereference. In `indirect_projected`
the second inspection conflicts with a mutable borrow of the
component. By contrast, a field disjoint from the borrowed
one cannot obstruct the loan. [Replay](../src/steps/replay/loans/invalidations.rs)
counts actual conflicts in operand order. The [reader](../src/steps/audit/contract/basis/conflicts.rs)
takes the first comparable access after each issue by a
backwards scan. For each claimed read conflict it requires
the compiler invalidation at the access instruction and the
absence of an earlier one on that visit.

Check the supplier at each selection. For equal places
these receipts agree, since a replacement would already
have obstructed the loan. Through a pointer the same
argument applies to the pointer receipt. For unequal
comparable places a fill can have changed the supplier of
a child before the issue. In `copy_field` the issue uses
that new supplier and the subsequent whole copy uses
the original parameter. In `copy_first` the order is
reversed. Each operand must still have its own reaching
supplier by the [field rule](100-fields.md).

## E and F · The point before the fork

Use the occurrence of the actual operand for incidence,
including visits where it causes no loss. Each installed
pattern name has its own occurrence. In `on_one` the first
test through `p` can lie inside an earlier branch or after
the join. Only the visits on which a test is first can use
it as the cause of the loss. The mark for the later read
is owed on *all* its visits. The room test of 117 applies
to every dividing column, including one changed by another
column's read. No extra source position is introduced
between D and S. They have no intervening insertion point.
The two date tables have one entry per event. Each switch
group has at most three consecutive instructions.
