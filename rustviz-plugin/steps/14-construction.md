# From several inputs to one whole

In [fields](14/fields.rs) the two arrows on line 11 go straight to
`p`. On lines 21 and 24 the two arrows out of `a` take **different
Strings**. At the first arrow, `a` loses its initial value. Above
line 23 an attempt to borrow `a` fails. Above line 24 it succeeds.
Both arrows go to ◇1. On line 26 ◇1 delivers a single Parcel to `p`.
The Parcel leaves this function by the last arrow. None of those
three values drops here.

## Which functions?

Add one expression to the [whole-value language](13-wholes.md).
**Construct a whole with every input supplied once, in writing.**
Use a nonempty tuple, or a constructor of an admitted local struct,
local enum or the standard Option. Positional arguments, explicit
record fields in any order, shorthand and constructors with no inputs
all count. Use the resolved constructor. In [variants](14/variants.rs)
`Pack` constructs `Message::Label`. A call to a function with a
similar name is still a call.

Every input satisfies the existing expression rules. It has the
declared type after instantiation. In particular it cannot keep a
reference inside the new value. The act of producing it can involve
a borrow. No partial access, pattern, union field, omitted default
or `..`. Even `..base` supplying just one String could move it and
leave a sibling for later destruction. A base supplying no fields
could still run code. The unchanged `()` expression is the unit
literal.

Keep the earlier bounds. Charge an input at the first row of its
expression and a completion at the last row of the entire written
construction, including grouping, in addition to earlier charges for
the subexpressions. A pure input
still costs one. These are charges on the writing, independent of
the layout chosen. Keep the earlier rule on changing the source of
an unmarked calculation. Its visible delivery to a field ends the
wait. Compare `saved` and `changed` in [ingredients](14/ingredients.rs).
In the second, even the first input of the one-field tuple has yet to
be delivered when `x` changes.

## A · Prefixes and completions

Fix the compilation and ordinary path of [13](13-wholes.md). Extend
the prefix invariant by a stack of partially supplied expressions.
An entry has a destination, a constructor, a list of positions in
written order and the prefix already supplied. The position map is a
bijection onto the fields in declaration order. Tuple positions are
zero-based. A saved position has either a producer, or a typed literal
or unit with its own source and date. It has no public name. Trace a
non-Copy occurrence through a saved position into one resulting
occurrence. The trace describes the transfer, with no right to address
the field separately.

**Supply.** Start with the empty prefix. Evaluate the next expression
under the earlier rules, recursively using this rule at any child
construction. A read uses the then current receipt. Move takes it,
copy leaves it alone. A call or calculation produces a fresh result
on normal completion. A block tail can deliver to a waiting position
before the locals in the block leave. The next expression still waits
for them to leave. Extend the prefix with the result. Other slots
can change in the meantime. No rule changes a position already
supplied. Thus the two reads of `a` above retain their own receipts.
In `positions` the two copies keep different values and neither
takes `n`.

A direct literal requires care. Before the second field of
`(1, { 1 / d })` the first input has been supplied, even though
rustc can put the constant directly in the final aggregate. Associate
that operand with its own literal occurrence. Reading the constant
there and saving it until use commutes with every intervening effect.
There is no named access, failure, loan, destructor or allocation in
the read. The argument applies to a folded negative literal too.
Without this convention an editable gap could appear first and a
failed division could seem to precede both inputs.

Record the constant at the cut following evaluation of its field,
before evaluation of the next. A direct literal uses its token row.
It remains in both histories even when drawn only in the source.
A block or assignment delivering such a result uses its completion
row. Preserve the inner witness as well. Order constants at a common
cut by the ends of the field expressions, interleaving block closures
by their ends and putting the closure first on equality. In particular
an assignment delivering implicit unit can have an effect to its left
on the very same line.

**Finish.** With every position filled, consume the saved inputs by
the bijection and produce one result. The only new named state can
come from a subsequent installation. The parts owe no ordinary
destruction of their own. The result has exactly one consumer, an
installation, an outer position, a call, the caller or the end of
a discarded expression. This proves the invariant by induction over
the expression and over prefixes of the enclosing sequence. The
[interpreter](../src/steps/values.rs) uses the same destination
convention for let and return through block tails as before. A let
can receive its result before the end of an inner block. Its name
enters lookup only after its statement.

**Two orders.** In [replace_whole](14/replace_whole.rs), both
assignments save `a` and `b` first. The old value is the value of
`p` *after* evaluating those inputs.

| Assignment | Ordinary actions after the inputs |
|---|---|
| `p = (a, b)` | Drop old p if due, construct the tuple, write p |
| `p = Pair(a, b)` | Construct Pair, drop old p if due, write p |

In `last` the inner let takes the old value. The inner binding
drops and there is no replacing drop. In `replace_twice` the inner
write supplies the old value for the outer replacement. The same
test on occupancy and glue applies at each replacement. This is
also why the argument for whole static and dead drops in 13 still
works. The only added accesses to public names are whole accesses
in the input expressions. The aggregate initializes an entire
destination, a move consumes a saved occurrence in full, and no
new ordinary join is possible. In particular, a whole drop of
`Option<String>` may select None. No action on the unwind path is
promised by the page.

## B and C · The cut in a later field

A saved occurrence is ground, has no local region and will never need
its old name again. Consequently extending a prefix imposes exactly
the future named accesses of the remaining expressions and their
continuation. It adds no carrier of a borrow through the product.
For the selected spelling at an editable statement cut, apply the
[four separate edits](13-wholes.md) with the same independent supply
and preservation premises. A take needs the current receipt and
leaves later reads unsatisfied up to the next write. It can turn a
future replacing drop into a dead candidate. A write still requires
permission to replace even if a later input will take the new value.
At a retained replacement, the first conflict with a loan is the
drop. At a replacement with no such drop it is the write. There is
no edit between the actions in either row of the table.

The [carrier argument](11-calls.md) applies throughout production.
Assembly breaks the final run of copied or borrowed arguments into
a call, even for a Copy product. No end of a direct borrow can move
up past that assembly. A later argument that is a literal inside a
construction still has the completion of that construction after it.
Retain the entire enclosing stack of waiting call arguments. In
[waiting](14/waiting.rs) the saved argument of `see` still needs the
original loan of `p` above line 10. A mutable borrow there fails. In
`ready` the call has returned an integer, the loan has ended and a
mutable borrow above the tail succeeds. Taking `p` there breaks the
tail. In `indirect` the first saved input is just unit. The later
use of `r` keeps the loan alive. The issue, carrier and last demand
tests still range over every instruction, including scratch and
guard instructions within fields. There are no new sources of
region constraints in assembly itself.

## D1 · Why both readers succeed

Use the builder of the pinned nightly, under the same premises as
[the instruction argument](3-instructions.md). The following
correspondence is by induction at the operand and destination
boundaries, with all earlier cases unchanged.

* [Typed syntax](../src/steps/written/construction.rs) determines
  constructor identity by resolution, position by field index or
  ordinal, and checks all declared types. The [second
  reader](../src/steps/replay/construction.rs) uses the source for
  addresses, dates, written field labels and user type annotations.
  Its constructor and producers come from the actual aggregate.
  Completing admitted constructions in order of expression ends
  lists just these aggregates. Children finish before their parent,
  siblings are disjoint and evaluation is left to right. The direct
  assignment target is a place. Neither its evaluation nor a cleanup
  inserts a sibling on the ordinary path.
* Match the full MIR span, including grouping, before dating the
  construction. In [pack](15/parentheses.rs) the name moves on line
  28, Ticket is assembled on line 32 and Some on line 34. Grouping
  on lines 29, 33 and 35 leaves those dates intact. The
  [replacement](19-rows.md) and the arrow into `ticket` wait
  for line 35. A tuple assembled by the installing instruction
  itself finishes at that installation.
  The [first walk](2-values.md) uses matching pairs. Independently
  take the compiler's tokens, ignoring comments and whitespace.
  Omit the initial run of opens and final run of closes from
  consideration. The minimum parenthesis depth reached between
  these runs counts precisely the enclosing pairs. Indeed each
  surviving initial open has its mate in the final run. Every other
  initial open has already met its close at the minimum, so cannot
  enclose the whole. This also works with nothing between the runs.
  For a tuple leave one of these pairs. Its opening token identifies
  the tuple even in `((format!("{x}")), x)`, where rustc can omit
  grouping around a macro operand. For a record, variant or named
  constructor remove them all. Use the same rule to date a block
  or assignment supplying a constant position.
* Keep the complete span on every assembly event. The page reader
  still [identifies the expression](../src/steps/audit/listing/fields.rs)
  and each field by its full extent in HIR. [From the head](delivery-proof.md)
  it checks the completion row separately. Shortening the span to
  get the date right would lose the check on identity.
* In `rustc_mir_build/src/builder/expr`, `as_operand.rs` and
  `into.rs` evaluate explicit inputs in written order. `into.rs`
  collects a record by field index. `as_rvalue.rs` collects a tuple
  in order. Each non-immediate is moved from its own anonymous
  storage, even when that storage received a copy. Follow the
  defining instruction to that consumption. A saved literal keeps
  its source span, type and bits. On the source side use rustc's
  typed literal conversion. On the instruction side read the
  scalar itself, including its width through its type. An explicit
  unit is an empty tuple store. An implicit unit is a zero-sized
  constant. Follow them through scratch as well. In source order
  the number of completed events through each field end is exactly
  the cut of its immediate. Assembly and any replacing drop follow
  the last of those cuts.
* [Check](../src/steps/lowered/aggregate.rs) the destination type,
  kind, definition, substitutions, variant, arity, absence of a
  union selection and every actual input position and type. Compare
  any canonical user annotation, including the builder's change
  from a tuple constructor to its enclosing type. For a record,
  recover the permutation by matching labels to the actual variant.
  Consume each operand once. Check the producer lies in that field.
  A zero-input constructor still determines a type and variant.
  The private overflow pair remains on the separate checked
  arithmetic path. The [formatting check](12-formatting.md) consumes
  its private tuple too. A direct invocation in a field counts once,
  at its written call site. Even the generated printing block has a
  producer, the public call returning unit. It cannot count as an
  implicit unit constant as well.
* `stmt.rs` evaluates the RHS as an rvalue. In `as_rvalue.rs` an
  ADT already uses a completed scratch. A tuple is the actual
  installing rvalue. In the latter case check the target, the next
  write, and the left span used by `build_drop_and_replace`
  (`builder/scope.rs`), or the assignment span without glue.
  In the replacing case check both installing instructions against
  one another, including operands and destination. The cleanup
  twin belongs only to the exceptional path. The ordinary walk
  observes one installation. The retained-drop test checks the
  actual instruction point before dating it on the completion row.

This gives the same sequence of saved and completed occurrences,
slots, inspection and scope boundaries, demands and answers under
both readings. The earlier capacity tests count scratch, actual
uses and cleanup. An extra field consumes either an instruction
or an operand position. No type tree is unfolded to draw its
interior.

## D2 and E · From obligations to marks

Compare the two complete histories first. The consumer of each
producer determines the mark owed. A read, call result, calculated
result or child product that supplies a field has one contribution
there. **A field that is a written constant has no mark of its own,
since the source shows it.** This includes grouped literals, folded
negative literals and `()`. The literal's span covers the complete
field expression. Its delivery moves no owner and cannot end a loan.
An assignment or block can produce the same constant. Its delivery
out of that expression still has an obligation indexed by construction
and written ordinal. See `units` in [ingredients](14/ingredients.rs).
No event is needed for a fresh lookup at finish. There is none.

The [page writer](../src/steps/page/describe/construction.rs) can
use the column of a new binding directly when its completion writes
that binding next, the final deliveries form an uninterrupted run
through completion, there is no inner block, and no gap or loan
end separates them. Check backwards from the write. An immediate
takes no event but must have exactly the current cut. For
`let p = Pair(a, b)` both arrows go to `p`. Only the final receipt
turns on its full stroke. It can share the last visible input dot
on the same row. The only possible remaining inputs then are
written constants. Earlier short dashes give no right to use `p`.
With no visible inputs a single receipt suffices. Both `point` and
`units` in [constants](14/constants.rs) have one receipt.

Otherwise assign a numbered diamond in order of constructor heads
within the function. Each visible input goes to that number when
delivered. The finished value goes from the same number to its
consumer. With two numbered endpoints one arrow serves both roles.
A calculation or block ending in a constant has no source column.
Give that result a dot on a fresh column or its own diamond. An
unkept result without glue has just a completion sign. The ordinary
temporary and triangle remain due when the discarded product needs
destruction. Require the type and resolved variant at the outgoing
diamond, even when no inputs arrive. A fresh column has them on the
receipt. A fresh Copy result has no previous binding to lose. The
thin arrow to its consumer says where it goes.

The [page reader](../src/steps/audit/contract/construction.rs)
starts at the first contribution and checks forward, deriving
positions, intervening effects, destination and numbering from the
compiler history and declarations. It requires the exact words and
links for each contribution and completion.

For a replacement the reader still requires the three consecutive
actions in the order above. Project the two rows of the table onto
public accesses. Packing the saved inputs touches no named place,
performs no call, introduces no loan and admits no edit. There is
no intervening field evaluation or block end. Under the ordinary
continuation premise both orders therefore have the same public
effect, dropping the old receipt and then installing the new one.
An extension of an old reference encounters that same drop first.
Check one caption on the arrow and receiving dot saying exactly
that. Require the exact destruction identity on the triangle and
the actual product as the source. The outgoing stroke belongs to
the new receipt.

The [geometry check](../src/steps/audit/tracks.rs) requires each
payment at its ordered height, including block results between closures.
Only the indicated final visible input and installation, or the
specified replacement actions, can share the completion height. Check each
arrow at its actual endpoints, each drawn numeral and hit area,
and discharge unattached signs separately. Neither a later field
of the same type nor another occurrence of the same call or sign
can pay for a missing contribution.

## F · Reading back

Within a function read down the ordered tracks. On a direct arrow
the new column names the construction. Otherwise collect the
occurrences of the same diamond number. Read the source, field
name or zero-based position, type and resolved variant in the
hover. Follow its links to the supplier, any written field label,
the constructor head and, when present, the binding. Shorthand
can put two roles on one token. The two roles still have different
places in the sentence. Even if `None` is an alias for `Some` the
hover names Some. For `Answer` in [constants](14/constants.rs)
read the outgoing sign to recover No. Read literal fields directly
in the linked source in their written positions. The completion
names the result's destination or its role in the enclosing
construction. Follow the full stroke only from the receipt. The
old drop at a joint replacement comes first. Its order relative
to private packing is outside the displayed flow.

These instructions determine the ordered inputs, the position map
and the unique result of every visible construction by induction
from the innermost ones. They require no private event indices.
They determine no private scratch names, layout of an ADT, extra
drop of a field or runtime scalar answer. The earlier reading of
calls, loans, scope, strokes, gaps and independent actions is
unchanged.
