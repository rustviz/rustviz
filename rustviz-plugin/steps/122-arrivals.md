# What must be remembered at a header?

The generator of [121](121-positions.md) found three programs with
few enough arms but too many combinations of *earlier assignments*.
An address or an unhealed loss at a header needs a supplier.
A superseded assignment to the same place can no longer supply it.
Its initialization bit still belongs to rustc's comparisons.

Separate the two questions. For the next visit keep the occupying
receipt or unhealed move at each name, with the full address,
obstruction, outstanding generation and lifetime obligations of
[86](86-while.md). Keep the distinction between an initial and
a returning arrival. Each incoming edge owes its own evidence of
the first loss and the last demand, as before. Changing an earlier
initializer must no longer duplicate a whole body once these
questions have identical answers.

## Checking every initialization bit

On the compiler side consider each named root separately. An
initialization generates a bit at its instruction or successful
call edge. Moves leave these bits alone. StorageDead clears every
bit for that root. Transfer over a path is therefore the union
of the generations made since the last kill and, if there has
been no kill on the path, the incoming set.

Take the union at the header of the sets at all incoming edges,
including the prelude. A bit survives an arbitrary number of
turns exactly when some source of that bit reaches the header
and each later turn keeps that root alive. Once at the header
it may enter any of the represented body paths, irrespective of
the controlling expression. A bit carried through a returning
path brings no new bit back to that header. One union suffices
for a single loop.

At each checked instruction or edge keep both the existing
generation bits of its witnesses and the roots on which some
path from the header has no intervening StorageDead. Add the
header bits on just those roots. Require exact equality of every
initialization bit with EverInitializedPlaces, and of every
missing root with MaybeUninitializedPlaces. Only then project
to the yes or no question for a second assignment.

This does not identify different reference generations, change
the capacity of a drawing, or collapse sequential independent
choices. A static tree can by itself exceed the limit. So can
a genuinely large set of live addresses.

## Checks

[Choose a book](122/new_assignments.rs) can make any of four
replacements in order. The last assignment always supersedes
the others. There are 35 paid visits. One reaches the header
from above. Each of two entries to the test has a skip and
sixteen returning paths. Dropping the option to keep a ticket
across a continue would wrongly identify the two assignments
to the ticket in the last function. Two installations and two
possible addresses give four returning states and 31 visits.

In the middle function one choice puts a cover into the book.
The other replaces it with a new book. Both immediately change
the book again. There are seven visits. In MIR I expected four
initializations of the book including the argument. There are
seven in the inventory. Each drop also leads to a cleanup
installation in case of unwind. Exactly four reach the header.
Delete the bit from the arm missing on the representative route
or add one for the closed cover. The comparison with rustc
rejects both changes.

On the 144 examples generated in [121](121-positions.md) three
shared examples exceeded 64 visits before this change. All 144
now draw. I asked rustc about 61,382 proposed edits on those
pages. It allowed 36,619 and refused 24,763, in each case as
predicted. This tests the identification of the arrivals. It
does not prove it.

## On which visit was a reference lost?

In [close_on_continue](121/local_book.rs) a question on L6
mentions a book that went out of scope on L11. The permission
is correct. Add “in an earlier iteration” to tell the reader
how the end on L11 can precede this question. An action in the
prelude also precedes this visit but must never get that date.

For the drawing, an action before the first event on this
piece belongs to an earlier iteration if its written occurrence
is within the loop. For the check, look for the corresponding
paid occurrence on a compiler visit. A prelude has entry zero.
An earlier test or body must have a nonzero entry and a path
back to the header. An action on an exit cannot supply the
history of a later visit. Compare both endpoints of the range
and the kind of action as in [115](115-occurrences.md).

Keep the date with each reason, even when several reasons
jointly explain the loss on all visits. Count the visits of
the whole alternative before choosing “may”. Combining subjects
or omitting a shared verb must still account for the dates.

## Repeating the reading

The four functions in [when_the_book_changed](122/when_the_book_changed.rs)
give the same refusal of a new use. On L7 the reason is a store
in the prelude. On L22 it is an assignment on the exit. On L28
the replacement on L29 is possible on an earlier turn. On L36
two different earlier assignments are possible. The tests change
which earlier dates the page reports, when it says “may” and the
origin of the operation.

The first two subjects in [show_loops.py](122/show_loops.py)
compare a later need at the test, in the body and after the
loop. Prepare the driver's page output for each of the examples
listed there as `name.page.json` in one directory. Pass the
directory to the script. The HTML on stdout includes the drawing
key and browser code. The source directories in order are 69,
86 twice, 87 four times, 121 twice and 122 twice. The rejected
examples come directly from 87. The HTML runs offline.
## Which files meet the other steps?

These 135 files were already on 4e9786ebe. Paths in the first two groups start at the repository root. The rest start at `rustviz-plugin/src/steps`. New modules and examples are omitted.

Show the two loop arrows in the key and follow the selected visits in
the browser. Keep the example copy of the helper identical. The sentence
about calls is the one from 120-key.

    playground/frontend/public/ex-assets/helpers.js rustviz-lib/src/helpers.js
    rustviz-lib/src/key/key.css rustviz-lib/src/key/key.html

Register the examples, check the two new arrow samples and their ink,
and expect formerly excluded loops to be drawn.

    rustviz-plugin/steps/branches.rs rustviz-plugin/steps/check.rs
    rustviz-plugin/steps/page.rs rustviz-plugin/steps/page/key.rs
    rustviz-plugin/steps/page/strokes.rs rustviz-plugin/steps/wholes.rs

Represent the paid part of a visit, its successor and what an edit
needs. Register the loop readers and observe the constructor before MIR
simplifies it.

    answer.rs facts.rs history.rs mod.rs paths.rs

Recover tests, blocks and choices including their unreachable text.
Match the two admission walks.

    audit/barriers.rs audit/barriers/expressions.rs audit/barriers/holders.rs
    barriers.rs barriers/expressions.rs written.rs written/branches.rs
    written/interface.rs

Match headers, expressions and transfers with the compiler's
instructions. Stop each visit at a real edge.

    lowered.rs lowered/flow.rs lowered/flow/cases.rs lowered/flow/conditions.rs
    lowered/interface.rs lowered/transfers.rs

Carry a receipt, its loans and its possible first losses through a
return to the test. Follow the next uses promised by an edit.

    values.rs values/carriers.rs values/choices.rs values/choices/edits.rs

Replay each visit, check storage and initialization at each paid cut,
and match loan issues, conflicts, ends and returned references with
compiler facts.

    replay/construction.rs replay/control.rs replay/loans.rs
    replay/loans/activation.rs replay/loans/calls.rs replay/loans/conflicts.rs
    replay/loans/definitions.rs replay/loans/departures.rs replay/loans/edits.rs
    replay/loans/format.rs replay/loans/instance.rs replay/loans/invalidations.rs
    replay/loans/pointers.rs replay/loans/relations.rs replay/loans/storage.rs
    replay/mod.rs replay/outline.rs replay/places.rs replay/questions.rs
    replay/runtime.rs replay/tests.rs

Preserve dates, support, reasons and the links of a sentence, and read
its actual words back.

    audit/speech.rs audit/speech/across.rs words.rs words/across.rs

Order operations and questions on the visits they cover. Combine effects
only at a common occurrence and distinguish what returns from what
leaves.

    page/branch.rs page/branch/strokes.rs page/branch/table.rs
    page/branch/table/consequences.rs page/branch/table/gaps.rs
    page/branch/table/incidence.rs page/branch/table/marks.rs
    page/branch/table/paint.rs page/branch/table/paint/collect.rs
    page/branch/table/paint/common.rs page/branch/table/paint/release.rs
    page/branch/table/payments.rs page/branch/table/position.rs
    page/branch/table/questions.rs page/branch/table/schedule.rs
    page/branch/table/storage.rs page/branch/table/structure.rs
    page/branch/table/view.rs

Turn the resulting dates and obligations into intervals, links, marks
and routed arrows.

    page/describe.rs page/describe/construction.rs page/describe/loss.rs
    page/describe/results.rs page/describe/stretches.rs page/layout.rs
    page/layout/flow.rs page/mod.rs page/model.rs page/project.rs page/svg/mod.rs

Reconstruct contracts and dates from checked walks, including the
supplier of a result and what an earlier borrower lost.

    audit/contract.rs audit/contract/arms.rs audit/contract/basis.rs
    audit/contract/basis/blocks.rs audit/contract/basis/blocks/arms.rs
    audit/contract/basis/chains.rs audit/contract/basis/conflicts.rs
    audit/contract/basis/coverage.rs audit/contract/basis/edits.rs
    audit/contract/basis/family.rs audit/contract/basis/permissions.rs
    audit/contract/conclusion.rs audit/contract/construction.rs
    audit/contract/excerpt.rs audit/contract/loans.rs
    audit/contract/loans/conflicts.rs audit/contract/loans/order.rs
    audit/contract/references.rs audit/contract/references/claims.rs
    audit/contract/references/claims/ends.rs audit/contract/results.rs
    audit/contract/statements.rs audit/contract/statements/suppliers.rs
    audit/occurrences.rs audit/witnesses.rs audit/witnesses/holders.rs
    audit/witnesses/holders/lifetimes.rs

Check the public geometry and claims for each required set of visits.
Check roles, body rows, capacity and captions even when a transfer has
no join. Update the non-loop move example with its explicit date.

    audit/capacity.rs audit/captions.rs audit/choices.rs audit/code.rs
    audit/listing.rs audit/listing/cost.rs audit/listing/fields.rs
    audit/listing/routes.rs audit/marks.rs audit/marks/branch.rs
    audit/marks/branch/destruction.rs audit/marks/branch/family.rs
    audit/marks/branch/family/gaps.rs audit/marks/branch/family/payments.rs
    audit/marks/branch/family/remaining.rs audit/marks/branch/lane.rs
    audit/marks/branch/strokes.rs audit/marks/stretches.rs audit/mod.rs
    audit/tests/paths.rs audit/tracks.rs
