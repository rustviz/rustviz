# What holds between two dots?

Consider [swap and around](4/order.rs).

```rust
let t = a; a = b; b = t;
x = keep(x);
```

At the first semicolon of the swap, b owns a String. At the
second, b has moved. At both, t owns a String. There are six
answers, including two with the same words and the same evidence
of ownership. The *positions* of those two are different.

In `around` neither neighbouring statement answer explains the
dashes. Each says x owns a String. The move into keep leaves x
empty until the next installation. There is a fact to explain on
the way, even though there is no place for a new statement.
Also consider `pick(x, x = y, x)` in [pending](2/pending.rs).
Saying “empty until the call returns” would be false.

The claim is for the straight histories through [pointers](19-pointers.md),
after the [selection of columns](15-excerpts.md). Every length of
every retained column has a target. Its explanation is either the
answer for an edit, a scope explanation or a fact of the history
at the measured interval. For this last alternative, the fact can
describe the operation that the ink joins to its completion.
Height alone need not identify an instant in the execution.

## A and B · Which question?

Keep the [line starts](2-values.md) in the whitespace between
complete immediate items of a block, including its specified outer
margins. Treat its tail or final return as one item. Additionally,
for each adjacent pair whose left item ends on the row where the
right one starts, take the byte boundary p immediately after the
left item's final token. Call this an *inline* edit. Take it once,
before intervening comments, whitespace or empty statements.
There is no extra position next to an opening or closing delimiter
of the block itself. A single `x = keep(x);` in a one-line body
has no pair. A block used as the left statement of an enclosing
pair can end in `}`. It is a complete statement there.

The two rules select disjoint margins. Neither edits a token, a
comment, a delimiter pair inside an expression or the unreachable
suffix after a terminal return. An inline edit needs no semicolon
added to its left item. A tail can only be its right item. A
line-start edit following a unit tail retains the rule for adding
its terminator. All questions concern a single well-typed insertion
in the original program under the assumptions of [16](16-exclusive.md)
and [17](17-reborrows.md).

**Agreement on the cut.** In the [source walk](../src/steps/values.rs)
the left statement has completed, including any destruction,
installation, declaration or inner close. The walk records this
state before starting the next item. Child margins occur strictly
within one parent item. By induction on blocks this enumerates
all positions in source and evaluation order. A pair remains
distinct from its neighbours even if all have the same event count.

The [instruction walk](../src/steps/replay/outline.rs) reconstructs
the enclosing extents. It [lexes](../src/steps/replay/questions.rs)
their residual intervals, recording whether both endpoints belong
to items. Take the left byte precisely when the end and next
beginning share a row. The [page reader](../src/steps/audit/contract/basis/blocks.rs)
takes adjacent pairs in each independently reconstructed close,
then orders the positions together with the whitespace breaks.
A line start comes before any inline position on its row.

At p count operations whose completion positions are at most p.
An operation of the left item can end exactly there. Every
operation of the right item needs at least one byte of that
item, even if no space separates the two. An inner close uses
the byte of its brace, before the boundary just past it. In a
margin with whitespace newlines this gives the same count as
positions strictly before any eligible line start. This is the
[operation order](3-instructions.md) argument applied at the
two ends of an empty interval as well.

**Membership of a slot.** At p require the end of its declaration
at or before p and the end of its block strictly after p. Use
the last such declaration of a name. Count deaths of storage
through the brace just passed, including deaths at the same
event count as a later death. In `after_the_brace` in
[strokes](19/strokes.rs), r can denote y before the closing
brace. At the next item on that very row y has left scope.
The source walk compares bytes, the [instruction walk](../src/steps/replay/loans.rs)
bounds the cut by actual storage deaths and the [page reader](../src/steps/audit/contract/basis/permissions.rs)
tests presence in its active set. The remaining questions are
unchanged. The proof of [19-answers](19-answers.md) takes the
prefix and suffix at a cut and the active slots, independently
of the amount of whitespace at the cut.

## C · Which value or loan?

Order operations by their history identities. Between consecutive
operations the last entry, empty declaration, installation or take
on a named slot supplies its occupancy. A write through a pointer
or a grant at a call can change contents without changing occupancy.
Thus “owns a String” or “holds an i32” establishes presence and
type alone. Moving a reference takes its slot in exactly the same
way. An expired reference can still occupy a slot.

A loan restricts its base from its issue to R, with last demand U
as in [the two dates](19-answers.md#c--two-dates-for-one-issue).
At the close of an intermediate pointer R can precede U. The
line on the pointer cannot go past R. A sentence giving the
end of the borrow names U, including when a different pointer
continues to use the value. A joined return on a call is dated
at the last contributing input, even if the issuer is on another
column. There is no intervening edit in such a group. The last
input can change the explanation even on an immutable column
whose two rails stay exactly the same.

The [writer](../src/steps/page/describe/stretches.rs) prepares facts
at their witnesses. The [layout](../src/steps/page/layout.rs) dates
those witnesses from the dots and arrows, including the particular
write at a receiving dot. The [reader](../src/steps/audit/marks/stretches.rs)
has the independently recovered facts of [19-answers](19-answers.md).
It dates the transitions from the measured marks. At equal heights
the final transition in evaluation order supplies the state below
the dot. For a segment from a to b, take the last transition strictly
above b and require its height at most a. This excludes a change
inside the segment. The same test for a loan uses containment of
the entire segment in the interval from issue to release.

Read the following table in order after discharging the edits and
the pending declarations. Each entry fixes one sentence in the
[separate vocabulary](../src/steps/words.rs) for a connecting stroke.
No alternative takes permissions. The [grammar](../src/steps/audit/speech.rs)
and [caption check](../src/steps/audit/captions.rs) require the exact
words and sites, with one identity for the supporting event and
column, or the departing slot for a terminal return.

| Phrase | Evidence required |
|---|---|
| “The value in the temporary … is dropped” | A temporary with an actual discard destruction. Its own semicolon supplies the link and date. |
| “goes out of scope as the function returns” | An outer binding and a terminal return whose end row is past. Require the binding and closing brace. No claim about reachable code follows the return. |
| “the borrow behind … can’t extend” | The first conflict on the path of this receipt, at or above a. Check type of access, date and the linked binding, owner, loan and obstruction. This can refer to a different column. |
| “reserves a mutable borrow” or “this … borrow … ends” | An issue on this place covering the interval. Check the addressed token and last demand. A reservation must go to the named call. Prefer a mutable issue or reservation, then the latest issue. This asserts one witness and makes no claim of uniqueness. |
| “is still being built” | Payments on a fresh directly built result before its installation, with the binding and the constructor head. |
| “is a parameter” or “this assignment gives” | The entry before the row of the body's opening brace, or a receipt whose enclosing item has yet to reach its last row. The type and assignment are known even where an edit could still extend the right operand. See [dates of writes](19-rows.md). |
| “has no value yet” or “moved … has no value here” | A declaration without an initializer or the unreplaced take. Link the binding and operation. Name a call only if that operand goes to the call, and link its occurrence too. |
| “holds” or “owns” | A reaching installation or entry with the stated type and no intervening take. There is no claim about identity of the contents. |

These cases exhaust the starts of a column. A named column begins
at an entry, declaration, installation or first contribution.
No final drop opens another segment. When a declaration is
unfinished its explanation instead names the exact semicolon that
introduces the new binding. A temporary begins with its transfer
and ends at its discard. Lexical shadowing does not change which
numbered binding the column and its evidence denote.

## D1 · Making space without changing the order

Associate an operation i with (i, ∞). A closing group after k
operations uses (k, end of block). A constant contribution after
k operations uses (k, end of field expression). Place the inline
edit at (k, p), after anything equal. Thus the closing dot of a
block used as a statement precedes the edit just past that
block, even if the next block closes at the same event count.
A return of a loan follows its own demanding operation, before
the next cut. The detailed order of ties remains that of
[the release check](19-pointers.md).

A mark spanning both sides would defeat this order. A shared
receipt and transfer are within one delivery. [Grouped payments](14-construction.md)
and [direct returns](11-calls.md) exclude an intervening break.
For [results given to another call](19-arrows.md), date the
transfer at the supplier. Never share a sign across a break.
Event adjacency alone fails twice in `before_the_result` in
[strokes](19/strokes.rs). The move of x into pass must precede
the two edits. The arrow from pass to keep follows both. On the
next line String::new must deliver its input before the edit
while pass returns after it. Each block costs zero operations.
The page reader dates the arrows and the signs before it checks
the two sides of the edit.

The [writer](../src/steps/page/describe.rs) merges retained moments
with the ordered inline positions having a surviving active slot.
Split that row into parts. An edit ends the current part and
opens another. Give each part at least one track, even if there
are no events to place. Within a part use the existing [placement
argument](delivery-proof.md). The edit runs from the last track
of the earlier part to the first of the next. The same pair
serves all active columns. Multiple bodies sharing a physical row
use the same stack from the top and disjoint horizontal space.
Taking maxima of their track envelopes preserves each separation.

For [shadowing](8-scopes.md) locate the part containing each
declaration end or closing brace. At an edit immediately following
such a token the lookup change has happened. Complete the
[partition](delivery-proof.md) at every dot, change from another
column, scope boundary, edit endpoint and change of intensity.
An intervening fact can therefore use the most recent change
on this column together with a covering restriction or a first
conflict. In particular, a joined release contributes a stop
even if the brush on the column does not change.

## D2, E and F · Reading the column back

The reader has no divider plan. It [measures](../src/steps/audit/marks/edits.rs)
the offered positions from the target paths in each column,
against the ordered obligations. Require one common endpoint
pair per inline position, increasing, nonoverlapping and on the
correct row. At the [measured operation order](../src/steps/audit/tracks.rs)
the last event on the left must be at or above the top and the
first event on the right at or below the bottom. Use the same
byte tie rule for closes and constants. Monotonicity extends
these inequalities to all marks. Count both ends as tracks.
The completed [grid](../src/steps/audit/code.rs) must have
exactly two tracks in that closed interval. This also covers two
successive positions with no dot between them.

Each offered edit must have its own gap identity and active
binding, the [whole answer](19-answers.md) and a sentence
licensed by that answer. The source ranges additionally include
the final token ending at p. It can already be the closing
brace explaining a conflict. Equal ranges are underlined once.
Even two instances of “t owns a String” in swap now lead to
different semicolons.

Take the union of required cuts for each column. Consume exactly
one stroke between each successive pair. On a join require the
derived fact above, including where it occurs on the page. Check
the opacity and shape separately. A settled piece of an expression
can have full ink without an edit. In all cases check a transparent
target of width 13 from the top to the bottom. Each of the double
rails is at most 2 + 0.8 units from the centre, and the widest
single stroke extends 2.5. The checked group supplies its unique
identity, interactive class and linked explanation. This accounts
for the ink even if an entire mark has lost its interactive class.
Crossing arrows and endpoint dots still have their own targets.
The geometric statement concerns coverage of the paths. Actual
pointing also assumes the delivered helper, CSS and a browser
preserving those hit regions.

An [excerpt](15-excerpts.md) removes whole connected components.
A terminator adds no addressed name. Connecting facts cite the
column, an installation, a transfer, a conflict, a loan path or
a close. Each other subject reached this way is already required
by the corresponding transfer, reference supplier, held input or
loss. A temporary's semicolon and a departure's brace introduce
no extra subject. Apply the position rule to the surviving
columns. A position with no surviving active column has no
stroke to draw. The inventory and notices remain required.

**Limits.** In the grid and ancestry bounds add one to the source
height per inline position. Count them even for a run of `();`
with no marked operations. The [cost check](../src/steps/audit/listing/cost.rs)
recounts from the complete items of each block. The page budget
still charges every answer and demand and the actual serialized
size. These bounds establish the terms charged, without a claim
about elapsed time.

**Executable checks.** The [page tests](page/strokes.rs) start
at the visible paths, check coverage, and distinguish the dates
in the two call examples. The [mutation tests](../src/steps/audit/tests/answers.rs)
trade positions with equal answers, delete a position, offer a
permission inside an expression and place the refilled value too
early. The [compiler probes](../../rustviz-lib/tests/common/page.rs)
recover p from the linked terminator in the actual page and test
the selected binding by its source spelling. They also try the
ordinary line starts. These experiments test the argument on
particular inputs.
