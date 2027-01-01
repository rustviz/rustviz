# A field on the way to a join

Both arms of [before_the_last_field](58/products.rs) start by
taking a String for element zero. Neither of those transfers
makes `pair` available. The second delivery on the first arm
also finishes `pair`. On the other arm the two inputs and the
receipt occupy three different rows. There is one variable
below the choice. When it goes out of scope there is one
whole tuple to destroy.

## Rule

Keep [57](57-calls.md), with [14](14-construction.md) and
[15](15-vectors.md) for a whole construction at any ordinary
expression position of the enlarged language, including an
arm's result. Check each input in operand position, inheriting
argument position inside an argument. An input can contain a
block, calls and further constructions. There is no dispatch
between beginning to fill the fields and delivering the whole.
Keep the separate restrictions on a test. For instance a call
can take a constructed enum as its argument. The enum itself
does not acquire a new test rule.

The rule uses the charges on all the written inputs and their
completions from 14 in addition to the charges for the choice.
The inputs add no branching factor. As before, apply the
per-function limits before expanding into visits.

## A · Passing the destination down

Use the product induction of 14 between adjacent decisions.
The input sequence is the sequence of evaluations in the
written order of the fields. A field can have a different
index in the result. Record the index, the actual saved
operand and the completion of that evaluation. With constants
use the same cut and expression end as in 14. A contribution
can remove the only receipt of a binding. A later input can
install another one. Neither operation waits for the completion
of the product.

There is a unique consumer. For a fresh binding or the caller,
pass the destination down the arm as in [23](23-results.md).
For a waiting assignment or argument deliver first to a saved
place as in [29](29-stored.md) and [30](30-arguments.md).
In [later](58/ordering.rs) these are four successive effects
on the first way.

1. Supply the complete `Some(s)` to the waiting place.
2. Drop `t` at the close of the arm.
3. Drop the old value of `x`.
4. Move the saved result into `x`.

There is no additional transaction at the join. The value
is already complete before the close. A constructor used as a
direct argument in a different call has no such waiting
assignment. For a discarded construction use [45](45-temporary.md)
including the case with no drop glue.

**Replacement.** Suppose instead the expression is an
ordinary assignment after a decision. In `replacement` and
`tuple` a move on just one arm means destruction is due on
just the other. Keep both orders from 14. A tuple is the
installing rvalue, so destruction precedes packing. An ADT
can already be packed when the old value is dropped. On
either visit the old occupant is determined after the inputs,
and any destruction precedes installation. Thus a claim of
that precedence can be made without claiming an order between
destruction and private packing.

## B and C · A local proof at the inputs

The answer at an insertion in a later field takes all the
earlier operands as given and leaves the entire continuation
to check. As in 14 none of these saved values has a reference
component. A loan needed while producing one can end within
the construction, and a name can still carry a loan across
it. Apply 19 to each evaluation, including its blocks. The
supplier and consumer of an intermediate operand both lie in
the same straight piece. Initialization and ever-initialization
have exactly the updates from the individual transfers. A
subsequent demand for one of the names, including the need for
a whole value before a later take, propagates through these
updates by the old rules. The first incompatible operation on
each prefix remains the obstruction to extending a loan on
that prefix. Apply the decision and join arguments of
[43](43-contract.md) and [51](51-answers.md). The product
introduces no new way for a proposed edit to require a loan on
another visit.

## D1 · Matching the complete operand

[Replay](../src/steps/replay/construction.rs) obtains each
constructor and all its saved operands from the actual
instruction on this visit. The source order by increasing
expression end, innermost first on ties, agrees with evaluation
by the proof of 14. Restrict both sequences to the reached
blocks. At a dispatch no partly evaluated construction can
remain. At a join any result still to be consumed is already a
whole operand. Consequently restriction preserves the
bijection, even for a field containing a further construction
or the invocation of `vec![]`. The marked arguments and
generated operations remain subject to 42 and 46.

At a chosen delivery the [terminal expression](../src/steps/replay/mod.rs)
recovered from that arm must be the **entire** construction,
and its head must lie inside. A head anywhere in the arm
would admit the inner tuple for the outer `Some` in
[grouped](58/numbering.rs). Check the precise input of the
write, return or save and require the same date of delivery.
Follow that operand into the receiving call or later assignment
when appropriate. The order and causes of destructions on the
ordinary walks are still checked, including the intervening
packing in the tuple case.

## D2 and E · One identity for every visit

Let `H` be the ordered set of head offsets of the reached
constructions, before applying any author request. Every
written head is reached on at least one visit by the coverage
of the choices. A tuple owns its opening delimiter after
stripping grouping. A resolved constructor owns its path, an
empty vector its invocation head. These cannot coincide with
one another or with the head of a public call. Multiplicity of
visits and distinct aggregate indices are irrelevant to this
identity.

For `h ∈ H` use a fresh column precisely when **every** visit
to `h` satisfies the direct-delivery criterion of 14. The
[writer](../src/steps/page/describe/construction.rs) starts
at the final operand on each visit and tests for an
uninterrupted sequence backwards. The
[page reader](../src/steps/audit/contract/construction.rs)
starts with the first contribution and checks forward.
Each also accounts for constant inputs, closes, intervening
breaks, loan ends and the adjacent installation at the actual
declaration. Thus both take the same union of the heads
requiring a separate sign. Number that subset in source order.
In [assemble](58/numbering.rs) the earlier arm alone pays
for ◇1 to ◇3. The construction below the join is ◇4 on
**both** visits. The number denotes a written expression,
independently of the execution order of nested constructions.

For each remaining direct construction, a fresh column can
start **before** the arm's delivery. Require the exact prefix
of visible inputs owed by its fields, entirely within the
chosen arm, with no access to the unfinished product, then the
whole receipt. When the last input shares a row with completion
use one dot with two items. The first item agrees with the
source endpoint and arrow where there is a transfer, the last
with the installation. Direct literals still require their
source evidence. A dot carrying a destruction has instead the
separate previous occupant item from [56](56-drops.md),
qualified against all visits to that dot. Its other item
names only the transfer into the binding.

For a saved product use the result column on just the visits
to that leaf. Require the adjacent assembly and save in one
group. The receiving mark of a call uses the specific delivery
when it takes a choice result. Otherwise a glyph belonging to
one arm might be justified just by the presence of this call
on the other. For a constant delivered between events order
its track by cut and completion byte. This places it after its
own closing block and ahead of the following operation, even
on the same row.

## F · Reading the product back

Project each sign and arrow with its mask onto the actual
visits. Resolve the diamond by head and the inputs by head and
ordinal or by their own operand occurrence. The inverse for
the product type uses the same head as the diamond. Read a
standing sign at its own event or constant date, and an
endpoint at its transfer. Require all contributions, the
whole result, the binding or consumer, the individual links
and the correct payments of the shared tracks. A second or
missing payment, a changed position, a wrong ordinal and
putting an otherwise correct sign on a different set of visits
all fail these comparisons.

Reserve the full measured sign width, including each additional
digit, next to its own lane. The pitch computation includes
the arrow length and sign radius plus clearance for a
neighbouring hit strip. Check the actual rectangles against
each other and all incident verticals, including those on the
other legs. Their heights enter the row bounds of 55.
Projection of an [excerpt](58/excerpt.rs) joins constructions
across visits by the same unique head before removing any
components. A surviving sign keeps its original number.
Hence a gap in the numbering can be an author choice, and
cannot license omission of a visible input or its result.
