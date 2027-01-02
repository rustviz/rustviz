# From the operation table to the page

In [first](68/direct_order.rs), line 10, `pair(&a, p)` uses
two references. The borrow written `&a` ends on the outgoing
arrow itself. There are also two arrows back, one to `a`
and one to `b`. Each visit uses just **one** of those arrows.
What orders them?

Look before shortening. Denote the direct payment by `D`
and the payments for `p` by `A` and `B`. The first visit
owes `D B`. The other owes `A D`. Thus `A D B` is forced.
Showing `D` at its input leaves `A B`. Paying `D` before
building the order would lose the constraint and let `B`
come first. Moreover `D` is explained at the first input,
while the borrow runs through the **last** input. The column
of `p` can date a change in the column of `a`.

## Statement

Use the language, ordinary histories, contracts and limits
of [68](68-receipts.md) with [the joined page](90-joined.md),
on edition 2024. A through D1 are unchanged. In particular
the operation table adds no branch, no inferred use and no
hypothesis about the value of a test.

For D2 and E we now construct the whole page of a member
from the [table](68-table.md), including the local
descriptions and measured strokes. Under the same size and
clearance hypotheses there exists such a drawing. Each mark
is a realization of a nonempty obligation. Each obligation
has its prescribed visible realization, possibly a part of
a larger mark, with the stated sites and domain. For F
restricting the visible drawing by a visit and expanding the
groups recovers the ordered account of that visit. The
conclusion concerns the distinctions in the key. It does
not reconstruct unmarked arithmetic or distinguish two
runtime executions that take the same arms.

## The expansion used here

Use the position, uniformity and order lemmas of 68-table,
with the following details.

1. In the order at a cut use the **byte** of an edit,
   including the byte immediately after the terminator for
   a [same-row edit](19-strokes.md). At equal bytes the close
   of a block precedes completion of its enclosing expression
   and the joins precede that edit. The heads of the remaining
   visits are unconstrained by choices in a disjoint arm. In
   particular neither equal instruction counts nor equal row
   numbers identify edits.
2. Extend the payment order separately at each position.
   First incidence in written arm order breaks ties among
   currently minimal elements **there**. In
   [some](67/retiring_base.rs) the visits return to `a`,
   `t`, `b`, `t`. Waiting for the fourth arrival at a
   preceding position cannot move `b` ahead of `t` here.
   Count the direct and storage charges too. Every edge of
   [the local order](68-releases.md) lies within one such
   extension or increases the position. Thus their
   concatenation still projects to the required order.
3. Apply the [call rule](19-arrows.md) of 90. For a marked
   result supplying another call keep **both** signs and
   the arrow between them. Share the middle sign of two
   such arrows only for consecutive call operations with
   consecutive positions, on the same source row and in
   the same domain, when the first is the only incoming
   transfer of the middle call. Require no payment between
   them. Count all incoming transfers before laying out
   either one. This supersedes the sign contractions in
   68-table. The arrows keep their own positions.

The [schedule](../src/steps/page/branch/table/schedule.rs)
therefore has an original ordered list of parts and a map
to levels. Direct payments go to the corresponding inputs,
storage ends to the retiring names, departures to the
first of their group, products to the final contribution
when eligible, and the two tips of 28 to the same stem.
The termination and common-domain arguments of 68-table
still apply. A pair of consecutive call arrows needs no
further carrier link.

## Describing a visit

The [writer](../src/steps/page/branch/table/view.rs) visits
only the parts incident on this row, in the original order.
It describes an ordinary mark by the event and consumer
on this very row. It gets every constant from its particular
field, every storage consequence from the retiring name,
and the rank of every local payment from the projection.
The only case in which a reference literal needs an extra
supply position is already distinguished by its key. The
receiving write still fixes the new receipt. A charge
assigned to a previous input can revise that input and its
last affected dot. The input is unique by the occurrence
lemma and precedes completion of the call on this visit.

A local description can give evidence to several parts of
one transfer. Conversely at a self-transfer there is only
one dot. Recover its [position](../src/steps/page/branch/table/paint/collect.rs)
from the local evidence before replacing local numbers by
public keys. A transfer identifies its sending action. A
constant has its field index, a departure its slot, a
release its local end and a tested temporary its destruction.
A packed product on a standalone input can give either the
input or the product as evidence. Both have the same carrier.
Split a local brace by slot. Keep the tips of a shared
stem distinct to this point.

Consequently different parts of the same level cannot
compete for the same contribution from one arrival. For a
normal level its arrow, signs and each of its dots have the
common roles given by uniformity. The [varying parts](../src/steps/page/branch/table/paint/common.rs)
are gathered separately. A possible old occupant pays its
own destruction before installation. A through-store changes
the pointee. The expiration of an intermediate pointer can
carry several groups of surviving demands with different
supports. For a [release](../src/steps/page/branch/table/paint/release.rs)
use the whole paying set for the owner and the sender
projection for the transfer and its possible second dot.
For each projection use the sites of just those witnesses.
For the additional assertion that a restriction remains,
test the corresponding place after all the ends on the
whole crossing, including arrivals owing no end. A partial
payment alone cannot establish certainty.

These constructions use equality to check an invariant
part on its whole domain. They never identify two actions
because the sentences happen to agree. In particular two
lists of descriptions need neither equal lengths nor equal
positions for a common action.

## From the levels to strokes

Induct on the written lists. At a mark update each row by
the contacts at its level as in 68-table. A loss on another
column terminates the old usable stroke exactly here,
unless a successor receipt covers the loss. For a direct
argument keep the double line until the last input and
use its actual outgoing ink there. A second release on this
owner can still be due. Splitting a level into two separate
tips changes one owner on each visit. No visit takes both
tips. Taking the meet on all arrivals gives the common ink
even if the set paying the owner is strictly larger than
that paying the arrow.

At a split take disjoint child lists and at the join take
their union by row. Each child returns precisely its incoming
rows by the entrance partition. Thus charges and contacts
preserve their premises back on the enclosing list.
Mark the columns touched by any child, including a cut or
a restoration without a dot. Reserve a lane for every
alternative of a continuing column, even when the child
list there is empty. The sum and maximum construction of
68-table gives finite widths. Apply the clearance argument
of [90](90-joined.md) to the tracks, also at edit dividers
and at the sign shared within a chain. Each event still
has the possibility of a fresh track except where adjacency
was established with that room already reserved.

For each local dot retain the events, destruction,
installation and end witnesses charged there. For a
combined direct loan retain the issue at the borrowing
input and the completion at the last input, from its
return list. A witness occurring on two endpoints has
the same height on both. No unshared earlier input can
date the completion. [Measure](../src/steps/page/branch/strokes.rs)
these facts for just the rows paying this dot. The union
is the set of local dates in the vertical argument of 90.
Indeed the construction preserves each local column in
order, charges both ends of a transfer at one level and
includes only the incident dots. Carrying witnesses avoids
using position in a queue as their identity.

Between heights use the latest applicable local facts,
then combine them over the visits traversing that piece
of line. At a break use instead the answers at the written
position, including both the local and the additional
interference witnesses of [68](68-receipts.md).
In particular the effect of a proposed use need not hold
on the adjoining stretch in the unchanged program.
For a single straight history keep the existing one-row
layout and local evidence numbers. The same operation
table supplies the marks and the new dividers. After an
author excerpt the next retained level, or the end of
the list, still determines the position of an edit.

## Reading back

Start at the actual groups, labels and geometry as in
[43](43-contract.md). The independent reader has the
written choices and the local contracts, with their own
payment order. It gets no occurrence table, schedule,
dot witnesses or track choices from this construction.

Follow a chosen arm at each split. Keep a partial dot
exactly on its incidence, even when the arrow is absent.
The independent [payment check](../src/steps/audit/marks/branch/family/payments.rs)
uses the owner changes and the individual returning
transfers. It can recover the sites owed by each of the
two supports. Direct and storage charges are read at
their carriers. On expansion use the date and the local
series of each such charge. The local order lemma recovers
every simultaneous charge once. An unrelated order of two
disjoint parts is immaterial to this inverse.

Follow each retained column on this walk. The measured
contacts and the checked adjacent tracks give the
endpoints and the local dates for its vertical pieces.
Use the [actual edges](../src/steps/audit/marks/branch/lane.rs)
to reconstruct the traversal sets. At each edit recover
the cut, declaration and all local premises as in
[51](51-answers.md) and 68. Across visits the union of
these restrictions gives the domains for the joint
statements. Parsing the visible sentences and checking
their underlines against these witnesses completes the
inverse. Removing an entire [excerpt component](15-excerpts.md)
commutes with this argument because both endpoints, the
dependent statements, cuts and restoration contacts belong
to the same retained component. An inconsistency under the
[publication rule](19-errors.md) withholds the entire
member.

The existence claim uses the expansion and the induction,
independently of the reader's refusal power. It assumes a
complete family in this language and the stated page bounds.
It gives no existence result for arbitrary histories, an
entry cycle, a new kind of supplier or a collection of
contradictory permission answers.
