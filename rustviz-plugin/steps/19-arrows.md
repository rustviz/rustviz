# Which call gets the result?

Read [groceries](19/between_calls.rs) without a hover. In
`take(String::from("x"))` the String goes from one call to the
other. On the next call the arrow carrying the eggs and the
dashed reservation both point to `push`. Its arrow back has
another ƒ. On line 22 the shaft from `position` is thin and
solid. The pair of coordinates can be copied. On line 37 the
same function has a sign alone. Nobody keeps the pair.

## A to C · One edge of the existing history

Work in a single body. Let `p` be the index of a successful call
with a whole result and let operand `j` of call `q` be `From(p)`.
Draw an arrow from `p` to `q` on the row of **p**. Follow the
[result convention](13-wholes.md) for String and the other whole
values, even when Copy. Use the transfer mode of the result.
The form of the receiver and the loans held at either call
cannot turn this edge into a borrow. Scalar results passed
directly on still have no mark.

The argument induction in [delivery](delivery-proof.md) gives
`p < q` and at most one such pair `(q,j)`. In particular, a later
argument can replace an input to p but cannot replace the value
already supplied. The [writer](../src/steps/page/describe.rs)
follows the destination of p. The [reader](../src/steps/audit/contract.rs)
starts at q and charges the supplier of j once. Both link the two
call sites in transfer order. Spelling, numerical equality and
common source rows are immaterial. On lines 26–28 the inner `keep`
feeds the outer one on line 27. The outer call returns on line 28.
The two signs for it underline the same name on line 26. At two equal spellings on the *same* line
the occurrences are still distinct.

An unused whole result with no drop gets its own sign. For a
[forwarded reference](79-joined.md) the arrow also identifies the
required inputs. Its receiving sign can explain a discarded
[reference result](37-unused.md) of the outer call. An abandoned
String goes to a temporary with a closing triangle. A value
supplied to a [construction](14-construction.md) has the diamond
as its destination. These dispositions are disjoint from the
premise above. No admission, event, loan end or permission changes.

## D · Which argument is which?

In one body read the arrows **into calls** from top to bottom.
**On one height, arrivals from columns come first, in any order,
then the other arrivals from left to right.** On one written row
the pairs clear of columns also follow one another from left to
right across heights. This keeps separate pairs in order even
with a column argument between them. Follow each arrowhead.
Returns to a variable, the caller or a previous lender are
outside this comparison.

**Order lemma.** Fix one occurrence q. Restrict the history to
the supplies of operands of q with incoming arrows. This gives
exactly those operand positions in increasing order. Indeed,
start with the receiver if any. Reservation supplies the operand
at issue, even if the call uses the loan only much later. Finish
evaluating each argument before starting the next. By expression
induction its supply lies within that evaluation. For a block use
the supply of the tail. This can be before some of the block's
drops and still precedes the next argument. For a nested call p
apply the induction to its arguments and then take p's result.
A scalar with no incoming arrow drops out of the restriction.
No step orders a call by the start of its name. In
`f(g(a(), b()), c())`, with all four arrows present, read a to g,
b to g, g to f, c to f. For [formatting](12-formatting.md) use
the argument tuple. A placeholder in the text need not have
that position or even be the only use of an argument.

Thus restriction gives the reading for each q, with the explicit
exception for two column sources. In [different_widths](19/call_order.rs)
the thick shaft precedes the thin one on line 10 and follows it on
line 11. On line 16 s supplies the first input, next to its own
column. On line 17 t supplies the second and must be lower than
the pair for corner. In [fixed](19/arrivals.rs) y can stand to
the right of x. Both arguments identify themselves by column.

**Sharing.** Place each transfer between calls in free space to
the right of the columns. Draw it rightwards. Only two such
transfers may meet at a ƒ, and they must meet exactly when all
of the following hold.

1. They take a result from p to q, then from q to another call.
   The first is q's only incoming arrow in the entire body.
2. The event indices satisfy `p + 1 = q` and both arrows have
   the same drawing row.
3. No loan end, block close or statement break lies at that cut.

Count every arrow supplying q, including those from columns and
diamonds. Use the full event indices and cuts in an
[excerpt](15-excerpts.md). An arrow between calls keeps its
whole component, including every input to either call. Thus
restriction can neither remove a competing input nor create
adjacency.

[An edit on the same row](19-strokes.md) can intervene with no
intervening operation. Assign the arrow to the supplier's side
of that edit. Require a fresh sign on the other side even for a
chain. On line 41 of [strokes](19/strokes.rs) it is the result
of pass that must lie below the two edits. On line 42 it is an
input to pass that must lie above the edit. The dates of the
two calls alone would leave both readings open. Measure each
shaft before checking the ends of the strokes.

The single input condition alone would not suffice. On line 9
of [arrivals](19/arrivals.rs) sharing the ƒ next to s would pull
the second pair to the left of Ada's. An outgoing result to a
variable could do the same from the far end. Keep all such signs
separate. On line 47 keep is the middle sign of a chain of three.
On line 51 the block closes between deliveries. On line 60 both
deliveries precede the close. On line 56 the other input to full
is on the preceding line and still counts.

**Room.** The [writer](../src/steps/page/branch/table/packing.rs) counts
incoming arrows and identifies continuations before placement.
On each drawing row keep the right edge of all space used so far,
initially the edge of the columns. Each new pair fits to its
right. Leave 5 units at either end, 10 on either side of each ƒ
and 24 for the shaft. A continuation takes only 44 more units.
The common endpoint is the immediately preceding rightmost sign.
No other moment can have intervened. Any other effect would need
an intervening event or cut, and the two events in question are
calls supplying results, with no construction, column change or
joint return of their own. Thus the preceding track is open and
the continuation has empty interior in common with all earlier
intervals. Only the common endpoint needs a single sign.

For an input from a column start a new track if a free input
already occupies the current one. Apply the ordinary
[placement test](delivery-proof.md) for other conflicts. A fresh
track always suffices. In particular the fixed arm beside a
column never has to accommodate a chain. Each step consumes one
moment and each arrow needs at most two signs. The existing page
and body limits apply.

## E and F · Reading back the order

Start from operands in the [contract](../src/steps/audit/contract.rs).
Check increasing supplier indices before the call, including
calculated arguments. For direct call suppliers also check increasing
source positions. These are disjoint siblings. Comparing positions
of nested calls from different levels would be invalid. Charge each
transfer once, with both occurrence identities, event, row, mode,
caption and source links. The instruction comparison establishes
the operands. The order lemma connects their positions to this
sequence. Neither spelling nor colour witnesses identity.

Recover centres from the measured hit shaft, visible shaft and
head. A transfer between calls must be horizontal, 24 units
rightward. Extend it by 10 at each end. A centre claimed twice
needs the same call and neighbouring event indices. Require
exactly one sign there. Three arrows cannot meet since two would
use the same side and overlap. An extra sign can pay only a
separately owed unused result. Require every such payment.

The [reader](../src/steps/audit/tracks/calls.rs) visits transfers
in supplier order, independently of paint order. Tabulate the
full list of incoming arrows per call. Require nondecreasing
vertical coordinates down the page. On a common height require
strictly increasing receiving coordinates for successive arrivals
unless both come from columns. Every fixed arrival stands left of
its own column. Every free pair must clear the last column to the
right. Thus after the first free arrival a return to any column
input would already fail at its first such step. Adjacent
comparisons suffice for the claim about **every** pair.

Also keep the right limit of the last measured free pair on each
row. Include pairs involving a diamond, retaining their own
direction and radii. A new pair must clear this limit strictly,
even on another height. At a required continuation demand a
measured meeting with the unique predecessor instead. The shaft
must still go rightwards, so this updates the limit strictly in
both cases. Reject any meeting left over. This proves the sharing
rule in both directions and rules out exchanging whole groups
even across different consumers. [Tests](../src/steps/audit/tests/calls.rs)
move complete pairs with their hit areas intact, join and separate
signs, and exchange operands in both histories.

**Limits of reading without hovers.** The order does not partition
disconnected pairs by receiving call, count arguments with no
arrow, identify a repeated spelling or order two independent
column inputs. Read the underlined occurrences for these questions.
The x coordinate of a result beside a variable says nothing about
when the arguments were delivered. Colour is a cue. The twelve
colours cycle with the event number, including events with no ƒ.
Even two calls on a row can therefore share one colour.

## At a later path split

The rule is per path. Identify both occurrences and the numbered
operand **on that path**. End a chain at every split and join, even
at a common row or spelling. If only one endpoint lies on an arm,
show the complete pair on the supplying path, with the receiving
call's identity and the same path condition. Start the receiving
call's further marks with a fresh sign beyond the cut. A common
prefix may carry a single pair only if every continuation owes
that same delivery. Otherwise keep the alternatives distinct,
including their guards. On projecting any one path, require
exactly one arrow per delivered result and no arrow for an
unselected supplier. No path split is admitted here.
