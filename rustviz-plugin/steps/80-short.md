# Which tests reach the next operand?

In `if a && b { first() } else { second() }` there are three
ordinary walks. One misses `b` and reaches the second block.
Two reach `b`, one for each block. In `let ok = a && b` there
are two walks. One misses `b` and gives `ok` false. One evaluates
`b` and gives its value to `ok`. Even if the latter expression is
a literal, there are two walks. The question concerns the compiler's
edges and the effect of a proposed statement, never a prediction
of which code will run.

## Rule

Use the assumptions of [21](21-if.md), [43](43-contract.md) and
[70](70-pointers.md), including the pinned compiler and Rust 2024.
Extend a Boolean expression by built-in Boolean negation and by
`&&` and `||` of such expressions, with ordinary grouping. Make the
extension recursively wherever a Boolean value is allowed, retaining
the enclosing expression's restrictions on other operations. The
condition of an ordinary `if` is one such use. A chain containing
a `let` condition has pattern matching with a scope of its own. A
`let` expression in that chain has no Boolean value to give to another
expression. The former rule for a single `if let` still applies,
including a parenthesized Boolean initializer. A method call on a
String or Vec to the inherent, shared, no-argument `is_empty`
has the ordinary receiver rule of `len`, returning a Boolean.
The old size tests apply to actual continuations.

## A · What is a decision?

A choice still has an extent and an ordered list of arms. For a
logical operator take its exact two bytes as the dispatch site.
Its first alternative has the right expression as body, its second
has no body. Use the existing fork, event interval and entrance for
both. In `a && b && c`, the left operands share a start. In
`if a && b`, the second operand and the condition share an end.
The two bytes distinguish the dispatches in both examples. Use the
whole test as before for the outer `if`.

Give each expression one of two consumers.

* **Value.** A destination wants a Boolean. The final operand
  fills it. Skipping supplies false for `&&` and true for `||`.
* **Test.** A consumer has two continuations. A negation exchanges
  them. At an ordinary leaf both continuations count, including
  for a literal. The first arm of an `if` takes true. A pattern
  switch has its own rules after evaluation to a value.

In **both** cases evaluate the left child as a test. It sends true
to the first alternative for `&&` and false there for `||`.
On that alternative evaluate the right child with the original
consumer. On the other, give the consumer the known bypass value.
A block, comparison, method or free call is an ordinary leaf of this
test descent. Its own operands and tails need values. Thus
`(a && b) && c` has three value walks and `{ a && b } && c` has
four. A saved value can be tested afresh. No identity or equality
test on Boolean variables is part of this rule.

Write V for the number of ways to a value and T,F for the two
numbers to a test. For an ordinary evaluated expression costing W
take V = T = F = W. Negation preserves V and exchanges T,F. For
conjunction with left l and right r the counts are

    V = F(l) + T(l) V(r)
    T = T(l) T(r)
    F = F(l) + T(l) F(r).

For disjunction exchange T and F throughout. An ordinary `if`
costs T(test) times the first body's cost plus F(test) times the
second's. For pattern dispatch multiply the evaluated subject's
cost by the sum over the alternatives. Charge the maximum width
for a sequence, addition for concurrent legs including each bypass.
These are structural counts before expansion. All summands are
nonempty, by induction.

### Why a word can contain a consequence

After an actual branch an enclosing test can already be answered.
Record that arm in the word as determined. It consumes no further
switch and offers no sibling at that prefix. Erase determined
letters and one gets the complete ordinary tree of [20](20-paths.md).
Conversely the two-consumer rule restores the letters uniquely.
At the first nondetermined decision every arm must still occur in
order. At a determined decision require exactly the specified one
throughout the prefix group. This preserves the leaf-list induction
including uniqueness and prevents the extra fourth walk in the
first example. A determined choice on one prefix still has a real
split on another. Follow the right expressions all the way to a
fresh test to witness it.

On the pin a logical result demanded as a value has a common
destination and a bypass write with the span of the whole operator
expression. An operand demanded as a test branches on a moved
Boolean with the operand's own span. In particular, a test chain
can have several edges to the same block and no such write. Follow
the ordinary edges, including destruction and storage changes along
them. For each leaf switch determine the consumer of that occurrence
through enclosing negations and right children. The first left
child or `if` condition reached supplies the dispatch. At a skip
continue outwards with the bypass value, stopping at a value context
or a request for a further right operand. This gives just the word
above by induction on the descent. Use only actual switch letters
when following the labelled retained-drop graph of 21. Count the
paths in the ordinary graph independently by summing over edges.

A bypass of a **value** owes the actual constant, destination and
occurrence. Its other way owes the actual operand in that same
place. Both pay once, even for `a && false`. A bypass of a **test**
instead owes exactly the consequent dispatches. Validate the
operand of each real switch and its polarity under negations.
Check the arm of the ultimate ordinary decision with the existing
arm witness. Apply the same occurrence, supplier and destruction
checks inside each entered operand. A right arm ends at delivery
to its consumer. For a stored result this is the ordinary common
continuation. For a direct test this is where the next decision
is made, possibly on the same edge. The postdominator of the
first switch in a condition can be past the entire `if`. It
cannot be used as the end of the right expression in that case.

### A dormant result

When a Boolean is stored, the compiler can write the result before
closing scopes in the right operand. For example the tail in
`let ok = c && { let book = make(); use_book(&book) };` can write
`ok` before destroying `book`. Keep the actual installation point
for the compiler's initialization indices. Date the public result
when the expression finishes. This projection is justified only for
a fresh binding still out of scope, the return slot or private
scratch. The value is Copy, carries no loan and has no destructor.
On the short interval in question only scope exits and delivery
bookkeeping can intervene. There is no read of the new destination
or place for a statement there. An assignment to an existing name
or through a pointer instead uses a private Boolean, with its real
common write after the choice. Never advance that assignment into
the operand. The same argument applies inside an enclosing arm
whose value is still being supplied.

## B and C · What is promised inside an expression?

There is no statement break in the punctuation, between the operands
or between a test and its result. Even across source rows only
the actual intervals between statements in entered blocks can
offer the edits of [2](2-values.md). A block on the right has its
own frontiers. Use just its entering prefixes. After the last
decision of a condition the first block gets only the first
continuation and the second only the second, including arrivals
on which the answer was forced. The location lemma of 21 applies
on each of these sets. In particular, multiplying the ways through
a test by two indiscriminately would lose definite initialization
in `if c && { x = make(); true } { use_book(&x) }`.

Keep the actual uses, moves, call loans and ends, even where no
edit is available. Apply the prefix rule of 70 to the expanded
words. A determined edge cannot remove the last remaining use.
That happens on the earlier real edge which made the answer
inevitable. A use in the right operand can keep its incoming
reference live up to this edge. On the other alternative it can
be the last use. Earlier call arguments survive through both
alternatives until the call. Their saved reference locals have
the same definitions and the same eventual consuming call on each
continuation. Their individual constraints still need the compiler
check. Never infer liveness from whether a later operand is drawn.

## D through F · What can be read back?

An action in the right operand has exactly the words entering it.
Its bypass can have an entrance release even with no expression
there. Use the cursor construction, column widths, tracks, leg
selection, joint permissions and destruction subsets of 21 and
[34](34-joins.md). Count certainty over all the visits to the
occasion. The current selection cannot improve an edit. In
`let ok = c && keep(s);` the move is certain at the call.
Below the join `s` may have moved. Only some visits to the exit
drop it. A short call borrow also needs the support of the first
leg even when the later state is unchanged.

Although choices are correlated, the two groups at a later split
cannot be confused with any preceding group. There is a prefix
where the later decision has an actual switch. Its two continuations
agree on every earlier choice and disagree at this one. Thus
neither leg can be an earlier leg. Source order and containment
still distinguish nesting from succession. All visitors to a
written parent encounter the same immediate choices in its arm.
Each group synchronizes at the common result even when a switch
elsewhere has also settled the following decision. The two-byte
operator and right expression give separate links. Selection
intersects actual supports and must respect their correlations.

The proposed omission is limited to an operator with nothing
public on either alternative. Scalar reads used only in the
calculation have the existing omission of [9](9-operators.md).
A right operand with any owed mark, end, block edit or nested
visible choice still needs its fork. A silent node has no
independent target to explain beyond that omission. Erasing
it preserves the order and support at every remaining occasion.
The omission never removes an ordinary `if` or `match`.

Check the reading from the compiler operations, their positions
and the written expression inventory. In particular check the
operator and operand boundaries against HIR, rederive the selected
body and the determined answers from the typed expression, and
spend the actual marks on those visits. Recompute the visible
fork obligations without the drawing's cursor tree. Retain the
checks for unrelated columns and uncoloured membership notices.
These arguments depend on the stated lowering properties of the
pin. The runs below can refute those premises or a claimed
implementation. They cannot prove the premises for every program.

## Two refinements to 21

In [after_test](80/lines.rs) two predecessors enter the first
block. The first position of 21 on the bypass is already in the
shared block. The first position after evaluating the second test
can still be one private StorageDead and a Goto earlier. It would
be wrong to check all arrivals at the shared instruction against
the bypass alone. Use the incoming edge at either limit of an arm
if the chosen position is that limit. In the middle the ordinary
point still applies. All histories passing through each selected
position must choose it. This equality is checked independently
for each frontier, even for a slot with identical bits on both
histories. The assigned values of all active slots are constant
on each prefix in this interval. Additional arrivals can be
admitted en route, so apply the location lemma to the **union
over the frontier**. An arrival coming in through another edge
is already represented by its own frontier point. Nothing in
this change relaxes the region or initialization tests.

A second consequence concerns the stroke on a leg. See
[given_on_the_right](80/lines.rs). The line immediately below
the calculation joins initialized and empty visits. The first
block receives only initialized visits. Therefore the stroke for
an incident leg is the meet of the individual strokes **on that
leg**. A meet over the incoming stem would throw away precisely
the distinction rustc makes. Keep individual states until the
incident support is known, even when no event changes the column
between decisions. Require a split when the differentiation would
otherwise hide a change of access. Check slopes and verticals
from the separate per-visit changes, as in 34.

## Checks of these claims

Before compiling the edits in [short_circuit](short_circuit.rs)
I expected E0382 after the optional move and before a refill
even in a block of the subsequent decision. I expected E0381
after a conditional initialization, but a successful read in
the block which requires it. A pending reference use or earlier
argument should deny assignment (E0506) and an exclusive borrow
(E0502) until its last use or the edge missing that use.
Extending the old address past a replacement should make the
replacement fail (E0506). The 32 edits gave these answers on
the pin, including the read inside an otherwise empty block.

The [word tests](80/ways.rs) include fresh and determined
tests. The [page tests](page/short_circuit.rs) ask for both
silence and the presence of marks. I expected the check to
refuse the removal of a leg, a changed link, wrong words,
wrong visits or wrong drop support. It refused these
[changes](../src/steps/audit/tests/short_circuit.rs). It also
refused synchronized mistakes in the two histories about inputs
from an entered or bypassed right expression and the consequence
of an earlier test. All are tests on particular examples.

## A calculation which used an earlier value

Consider `both(a && b, b = false)`, where the second parameter
has type `()`. The compiler accepts it. It can copy the old `b`
on the way through the right expression. The copy for the first
argument precedes the assignment. A page with just the assignment
and the later call would risk suggesting the new value. Indeed
the first version drew no page for this example. The source walk
had stopped following the copy at the end of the right expression.
The compiler walk followed it to the call, where the last
installation in the slot was different. A real switch consumes
the left input, but the logical result can depend on that input
just as well. For instance exchange the assignment for `a = false`.

Keep the within-operand test of [9](9-operators.md). It applies
to each calculation before it reaches a logical dispatch or
result. For the enclosing expression, complete the following
relation on one visit.

* A calculation depends on its arguments. A logical calculation
  depends also on the input of the dispatch which it finishes.
  It depends on the right expression only on the first alternative.
* Propagate dependence through scalar results of calls. Stop at
  the first marked result, write, saved result, return or final
  use as in 9. A field has its own occasion before the next field.
  A normal decision consumes its input. It never depends on its
  arms. An assignment supplies unit independently of the value
  it installs.
* The use of a direct Copy input by an operator needs the ordinary
  read dot of [66](66-reads.md) also if before this boundary its
  slot is written or can have been changed through a mutable grant
  or a call. Stop just before a final delivery into that very slot.
  Count that occasion on **all** visits to the operand when even
  one requires the dot. A read serving an argument directly and
  a load through a pointer keep their own rules.

Every supplier has at most one next consumer. Adding the left
dispatch input to the corresponding dependencies uses a previously
terminal input. Both inputs precede the result. Thus the relation
is still a forest directed towards later events. No write in
a missed operand can supply a change on this visit. Keep
the original 9 refusal if the within-operand test fails. An
intervening write in the extended part of a chain instead has the
witness of a logical decision between the calculation and the
consumer. No other new opportunity to cross a change is admitted.

The artist can carry the dates of outstanding reads forward to
each use, testing against changes already seen. Independently
the instruction walk propagates the final consumer backwards,
with the first later possible change in each slot. A change is in
the open interval precisely when the read's revision differs just
before the final consumer. Equivalently it is in the interval if
the revision differs by *any* intermediate use. This permits the
forward check to settle a read early. The page check applies the
instruction rule to the independently checked inputs, cuts and
operations. The union argument of 66 applies unchanged. There is
no new kind of mark, arrow, or statement break.

Reserve room for any mutable numerical read inside a logical
operand in addition to the previously charged reads. Mutability
is necessary for the value to change in this class. A simple
Boolean name here already pays for its occurrence. This is a
structural upper bound before either walk.

In [input_dates](80/input_dates.rs) I expected the five read
dots at lines 13, 17, 21, 25 and 29. On line 25 only one of
the two visits to the comparison writes to the slot before
delivery. Both visits should have the dot. I expected no such
dot for the next statement, a shadow, the write receiving
the result itself or a previously saved answer. The pin and
the [page](page/short_circuit.rs) agreed. Erasing the first
date alone failed the check.
