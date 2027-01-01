# The choices and the calls they contain

The induction step is the same for a call which receives a
Boolean, a call used to produce that Boolean and one made deep
in its right side. Fix an arrival at the start of an expression.
Each input finishes on a finite family of visits, and each
member supplies one value and the local changes of just that
visit. Continue to the next input on each member in written
evaluation order. Each visit keeps the already supplied values
and the still required addresses, including any address which
has outlived a change of its base. Deliver exactly that list to
this consumer. It determines the transfers, references and
possible destruction of the result.

At a short-circuit operator use the first input as a decision.
Its continuation either supplies the bypass constant or asks
for the second input. There is no incoming consumer of the
second input on the skip. An adjustment or intermediate result
belongs to the expression which incurs it, on exactly those
visits. A surrounding call and any earlier input of that call
still belong to both continuations. The rules for an end use
its compiler scope and the consuming event, never the relation
between two printed row numbers.

This is structural induction on the written expressions and
successive inputs. The compiler side also has to exhibit the
selected edges and every relevant instruction on that visit.
The page check must recover the input identities and the same
complete family in its own order. Independent counts at the
end of a whole statement would miss interchanged operands.

## Multiple sources for one address

Factor the two questions in [68](68-receipts.md) and the
[signature rule](75-choices.md). A use requests a particular
installation on its visit. A call result in that installation
can require several inputs by signature. A later statement
can request several different installations over its visits.
For each such use follow **every** required input of the
particular call on the relevant visit, stopping at the actual
definitions on that visit. Do this even if two of those inputs
use the same owner. Keep their evidence by issue. Only the
sentence about an owner can omit a repeated name.

A loan of a private receiver may cease to restrict a named
place without retiring the call result. Conversely the result
cannot invent a loan of a name when it came from a literal.
For a named mutable input, loss at activation still tests the
syntactic place as in 82. This can be a different question
from which actual address reached the call. Require the
answer to each independently.

## Order of integration

The choices branch already joins the bracket rule to the 67
account of possible suppliers. Use that common ancestor first.
The lists branch shares its bracket history. Only then apply
[20](20-joined.md) to the combined rule. Record the parents'
drawn bodies separately by complete source and heading. Every
one must remain drawn. This is a regression test on the existing
lessons and example files, separate from the argument.

## Where a definition stops

There are two different intervals. A name has a sequence of
values. The use at a write belongs to the old value. The new
one can be used only *after* that instruction. The actual last
use or a switch requiring the old value must fall in this
interval. Read all definitions and uses in instruction order.
Only a private argument local and the function's result have
one installation by construction. No calculation of a last
use for a name may run to the end of the function before the
next installation has been found.

Demand on a loan can go further. A saved input continues to
need its address, including predecessors, to its own call.
A transfer into an input lifetime can require it to Return.
On each issue take the part connected to the issue by demand
with no intervening break. Clip this interval at the first
replacement or storage end of its pointer base. Clip each
ancestor separately. The demand that would have continued
further is evidence for *why* it ends there. It has no power
to tie a later use through a new pointer to the old address.

For a dispatch shared by two written questions, distinguish
the physical switch from a consequence already decided on
this visit. The former contributes both continuations to
liveness. The latter contributes just the selected one. A
reader can recover the grouping from the dates of the
compiled switches and the choices justified by the operands.

## The same call after a different number of steps

In check_score the first argument to lead is the old current.
The second argument is already borrowed. On the right of ||
we assign current a new address. On the next line we can
already ask for a new statement. The call keeps both actual
inputs. In addition, the lifetime of the saved first input
requires the new loan through the same declaration.

All visits with this prefix give the same holders at that
break. But one continuation will run equal_score and one will
skip it. The future lead is event 21 or event 17 in the
original example. Event numbers identify a call **within**
one visit. Across visits identify the enclosing call and the
particular saved operand by their two source occurrences.
There is no loop, and the instruction reader has checked the
written call and all its actual inputs before identifying it
this way. Use the same identity for a demand through a
lifetime as for the address the call actually receives.

For a string slice, is_empty takes the same single shared
input as len. Its Boolean result is independent of the
lifetime. There is no new transfer rule here. Check that the
method belongs to the inherent implementation on str, takes
exactly that shared reference, and supplies bool. This matters
when the input was returned by an earlier call and its last
use is on just one side of a logical operator.

## Two issues at the same first change

Line 28 of [another_cover](84/chosen_title.rs) borrows b
twice. The two inputs are separate issues. The first conflict
for each is the mutable access on line 34. Taking just the
head of the list of conflicts placed one triple on the page.
Rustc refuses a later read even when *either* one of these
two borrows is the only reference to b passed on that arm.
When all arrivals have one signature the other argument can
be found among its links. Here there is no single call site
and that argument was lost in the join.

Use the rule of [67](67-carriers.md) for every distinct
triple. Each visit supplies one first change. Keep each issue
of the result whose first conflict is exactly that change.
They all supply the same reason and date. The separate reading
knows the mandatory inputs of the signature and can check
each argument link independently. All direct shared borrows of
the same value required by this result conflict together there.
No other loan on that visit can use this argument to justify
an additional link. Keep repetitions across visits only once
by issue site and operation. The sentence groups by owner as
before. This changes no stroke or wording.

## First regression comparison

I built the two parent drivers separately. For each revision
of each example I used edition 2024, requested the page and
kept the file path, full source identity, body name, range
and inventory decision. I compared with the joined driver
on the same sources. Counting once per body and revision,
3,465 drawings were required. All survived. The new inventory
had 3,489 drawings in 529 lesson files and 2,221 test files.
The one additional source, 5/shared.rs, is a module using
super. The existing file selection test compiled it with its
enclosing program. The plugin's 296 library and 575 lesson
tests passed. The comparison concerns presence. The page
reader checks content separately on each drawing.

## The operand positions in the table of 75

Left and right are ordered fields of the HIR binary node.
A short-circuit left operand must supply a decision and
finish its own temporaries. Its right operand is the body
of one alternative. Neither passes a pending calculation
to the other. Give these fields separate positions in
[the table](75-roles.md), each entering the value reader
with Finish. Other binary operators still enter with
Calculation. A logical expression *inside* another operand
has the role prescribed by its parent. Only its own children
get the logical positions.

The operand of a leading Boolean negation of a condition
inherits the condition's test. The operand of a value
negation is a calculation. Decide the distinction while
descending. The case of an if test is the base. Only a
negation with the test role can transmit that role. A
nested expression or an intervening block ends the chain.
The reader using the compiler's parents can check the same
induction on the ancestors. A swapped left and right, or
a negation of a value claimed as part of the test, must
fail even when no marks or scopes change.

An address can borrow a freshly produced value, including
a macro expansion. Its first reader must inspect the target
and its adjustments before requiring a place. Pass a
temporary's production to the ordinary expression reader
with the receiver adjustment already accounted for. This
applies both to a written address and to a dot receiver.
No extra field is introduced by the compiler's autoref.

## Bringing lists into the same rule

For all 8,645 heading decisions in the comparison above the
50-row table gave the same answer as the first join. Swapping
either logical operand for its sibling, confusing it with
a calculation, or interchanging the two kinds of negation in
[turned](80/ways.rs) failed the independent check.

For a list take the positions of [20](20-joined.md) on
each visit. Each element and each argument is a separate
written occurrence. At one position keep the set of input
loans required by its signature. At a use of a named pointer
take that set from the definition reaching this use on this
visit. At a later use after a choice join the possible sets
only after closing the lifetime requirements across visits.
A particular issue of a local has both an issuing occurrence
and a visit. Two instances of a saved operand can have
different event numbers for their consumer. A borrow of a
private producer has no named source to add to a sentence.
It still owes its issue, requirements, last use and storage end.

A comparison may borrow both operands and make a Boolean.
The test of that Boolean is later than the operation. It does
not acquire the operands. This gives the same proof as a
Boolean-returning call followed by a decision. In particular
a temporary String inside either operand of the comparison
may need its destruction *after* the comparison. Require the
drop prefix of the selected edge using the scope of the
expression that incurred the obligation. A skip has no
such prefix for the right operand. At a saved argument of an
enclosing operation there is no such early discharge.

The reader must check separately the source order, lifetime
incidence per input and destruction order. Preserve the
distinctive evidence for each list, conversion and comparison
on just the visits reaching it. Use the existing position
table to choose their readers. No second set of positions
is needed for short-circuit expressions in those inputs.

## Storage on an edge

The list reader expects several possible deaths of an unnamed
pointer but just one end of its unnamed owner. The latter fails
for the producer in [before_else](81/which_end.rs). On one
normal continuation the subject survives into the block. On
the other it is gone before the else block begins.

Use a single inventory of touches for private storage. The
checked topological order contains each normal visit as a
subsequence. A slot has one live instruction, one producer
and one consuming operation. For an owner that operation
is the loan. For an address it is a passage to its consumer.
Require this prefix on exactly the same nonempty set of visits.
Restrict the remaining touches to each visit in order.
Require precisely Dead for a pointer or a value without drop
glue, and Drop followed by Dead at the same span otherwise.
Require every touch on at least one normal visit and none on a
visit without the prefix. Give the end to Drop if present and
to Dead otherwise. Unwinding still has its own accounting.

## Who owes the end

Use the compiler's destruction scopes for ordinary operands.
The method receiver, written argument and operands of a trait
operation are all actual inputs in HIR. Strip written addresses
to find the owner. Read the required first access and later
adjustments separately, as for a named argument. Pair the
producer with this input, then use the owner's temporary scope
and drop glue to put the end in the ordered inventory. Sorting
by the end of the enclosing statement alone would give the
wrong answer inside a right operand.

A format invocation has an additional input list in the compiler
expansion. The printed-expression reader checks those addresses,
including which occurrences supplied them. The generated package
has its own consumer. Its operands can be released between that
consumer and the outer call result. Require its completions in
the same inventory of ends. On all paths compare every end,
including the ones without drop glue, with that inventory.

## A demand is about one loan

A list can carry more than one lifetime. A pointer to that list
also needs the outer address. Read off the named receipts and
pending operands for *each* loan, keeping the written holder
as part of the demand. A single holder can keep several loans
until different dates. Two contributions of the same loan to
the same holder at the same place count once. An arrival that
does not use the installed value still has to reach a dispatch
if another continuation of that prefix uses it.

On the page side collect intervals independently from the sources
of lifetime positions, the received value of each reference,
the operations and all continuations. Mix the intervals before
finding the connected component at issuance. Checking each
kind of carrier first would miss an interval joined to the
issuance only by a different kind. The page reader sweeps from
the last start backwards. Keep the last endpoint of each
component, clip on loss of the base, and check the end against
the result of the forward reading. A conflict in a later
component can bar reconnection to an earlier one. Check the
earliest blocker of an installation across both outer and
inner lifetimes, then stop the printed cut at its next receipt.

## First combined census

There were 232 formerly drawn functions refused before any
compiler comparison. I had assumed that the vector reader took
responsibility for all the generated array. It reads the shell
and asks the position table about each *actual element*. An
array element is an ingredient, like a tuple position. Enabling
that edge gives no new reader to the outer array on its own.
Every logical field also consumes one contribution.

A named pointer’s final use cannot be looked up while the
definitions are still arriving. Check its latest definition
and the compiler's actual use at the operand. Compute end
dates once definitions are complete. The outer region of a
declared but as yet empty slot remains an outer region even
without a local definition. Only the other positions can
impose a demand from the contents.

A call has already taken the original address when an argument
changes its base. The restriction on the old name ends there.
An end on a replacement records that original demand. Check
whether the demand reaches the call boundary even in that case.
For format operands the boundary can precede the result by
more than one instruction due to the ends just described.

The inventory of private addresses of references covers the
whole body. Check transfer at each actual assignment on a walk.
An address under a skipped comparison has no assignment, loan or
carrier on that walk. The address reader has already required a
single definition and use, and a matching storage interval on
every walk that enters it. Conversely, an ignored match subject
can constrain the lifetime of a slot that has no current value.
Keep its name available to explain the end even without a receipt.

A loan can reach a name inside a list as well as through a
reference. Ask both questions about the installation before
saying it carries a loan. Distinguish a later access to the
value from a mere mention in both cases. This difference
determines whether a sentence about another use is true.

The first combined test changed both accounts to give a Copy
value a destructor. The compiler listing would refuse the page,
but the operation check alone accepted the change. It had lost
its local check when the statement-wide ending queue was
removed. An invariant independent of the location of the scope
is still available. Each validated loan of an unnamed value
has one end with that value's drop glue. At a common close,
release the most recently scheduled first. Storage is scheduled
at entry (outer before inner), destruction at completion
(inner before outer). A discarded statement result is consumed
before any release due at the statement end. Check these
constraints on the operations themselves as well as requiring
an independently located scope and consumer in the listing.

Two precision checks at the join exposed distinct dates.

* `vec![n].pop();` returns a Copy option. Its Unused event
  records the disposal after the expression's cleanup. It has
  no destructor. In `vec![title].pop();` the option owns a
  String and its destructor runs before that cleanup. Compare
  the destruction order only when there is destruction.
* `let mut best = Some(&a); best = Some(&b);` can use best
  again. The first loan's release speaks about uses before
  the new value. Search all writes to this slot, including a
  write that installs no reference. The drawing walks writes
  backwards. The page check looks forward in all continuations
  sharing the prefix.
