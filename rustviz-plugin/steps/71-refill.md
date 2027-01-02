# 71 · A certain move and a possible new value

At the end of [again](71/after_a_move.rs) there are two
arrivals. Both pass the move on line 7. One owes a drop
of `s`, for the assignment on line 9. The other has no
value left. Rust rejects a read between lines 10 and 11.
The tooltip reads

> s moved on L7 and may not have a new value, so you can’t use s until you assign it a new value.

This is a correction to the application of the
[incidence rule](69-witnesses.md) to moves. The domain,
histories, rights and marks of [the join](71-joined.md)
stay fixed. Here and below “new” means installed after
the move, even if the value comes back unchanged.

## The claim

Fix the column of one declaration and a common cut
with arrivals `G`. At a scope end take the cut immediately
before destruction. Let `M` be the arrivals at which the
latest change of occupant is a move. For each of them let
`m(v)` be that move's occurrence. Use the token of the
place, including its position within a line. Put

    S = { m(v) | v ∈ M }
    T = G ∩ ⋃ { V(a) | a ∈ S }

where `V(a)` comprises all visits through the operation
`a`. The claim names precisely `S`. The dates are their
ordered distinct rows, with the usual upper bound for
three or more. Every token remains a separate link.
If `M` is empty there is no such claim. Otherwise

    ∅ ⊂ M ⊆ T ⊆ G.

Indeed each witness `v` of a vacancy passes `m(v)`.
By the order of common positions, each cited occurrence
precedes the cut on every arrival containing it. The
same is true on a stretch. Take two adjacent contacts
and restrict to visitors on that edge. An occurrence
cannot be on both sides of that edge since its column
has one position in the ordered trail. A local move is
current up to the next change of occupant. Its source
cannot be lent out directly while vacant. So the
visitors reading the move on a stretch are exactly
the corresponding `M`.

By the chain of receipts, after a move there can be
no return to never having had a value. A later move
also requires a new receipt first. On `T ∖ M` the
last change must therefore be an installation later
than the last cited move on that visit. This proves
the following three cases, with a separate clause
for a name that may still lack its first value.

* `T ⊊ G`. A move at one of the cited sites is possible.
* `T = M = G`. A move at one of them is certain and
  every arrival still lacks a value.
* `M ⊊ T = G`. A move at one of them is certain. There
  is a current replacement on some arrivals and no
  current replacement on the others.

The last case is the one that changed. The two sets
also explain why a test against just the final state
cannot distinguish the first case from the last.
Compare the inside and outside joins of
[nested](71/another_value.rs). Line 19 is certain
at the inner join and conditional at the outer one.

## What follows from it

A refusal to read at the break still follows from one
vacancy. Restrictions on the occupied arrivals remain
in force. In `borrowed` the new value is lent out until
`show`. The “Otherwise” clause concerns exactly the
complement of `M` among the two arrivals. It accounts
for the refusal to assign on the other arrival.

For a type requiring destruction, in the last case
the visits with an exit drop are exactly `G ∖ M`.
Each drop pays for the current receipt by the payment
rule. Hence “If it has a new value, that value is
dropped here.” The present tense matters. In `later`
the assignment on line 31 can run and its value move
again on line 33. Having received a replacement at some
time does not suffice. The [ticket](71/a_ticket.rs)
also admits a new occupant but owes no destruction,
so it gets only the statement of the move and possible
absence.

## Two readings

The [table](../src/steps/page/branch/table.rs) gets
`V(a)` from the column of `a`, prior to any reduction
by date. The [strokes](../src/steps/page/branch/strokes.rs)
restrict each such column to the edge and union the
occupants' contributions, carrying the two sets
separately. This is the ordinary table, whose first
event is zero on every visit. A caller with a prefix
as in [68](68-table.md) would owe the incidence of
each earlier move separately. It cannot use the bits
of a different table for `T`.

The [other reading](../src/steps/audit/occurrences.rs)
indexes all move events by token and checks their visits
against the intersection of the containing arms.
It reconstructs `S` and `M` from each chain of receipts,
also on the [measured edge](../src/steps/audit/marks/branch/strokes.rs).
The [conclusion](../src/steps/audit/contract/conclusion.rs)
requires all dates and both sets, even if a change to a
proper subset leaves the verb unchanged. The
[destruction check](../src/steps/audit/marks/branch/destruction.rs)
also looks backwards from each occupied exit for an
earlier occurrence in `S` and checks the qualification
against the actual drop witnesses. Finally the
[grammar](../src/steps/audit/speech.rs) reads the
certainty of the action separately from that of the
vacancy. Neither spelling of “may” can pay for the
other. This discharges the changed clauses of D and
the reading of their marks in F. A, B, C and E use
the same premises as before.

An additional [installed check](../../rustviz-lib/tests/common/page/loans/extension.rs)
for “Otherwise” has only the source and the published
page. There the two arrivals give exactly one vacancy.
Intersect the sets on all legs enclosing its token.
One arrival through the move requires “may have moved”.
Two require “moved” and qualify the replacement.
Exchanging these two readings between `borrowed`
and [other](28/other_owner.rs) fails the check in
both directions.
