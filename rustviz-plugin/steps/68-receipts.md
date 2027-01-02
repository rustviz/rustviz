# Changing a reference

[Which string is longer?](68/longer.rs) The use of `best`
on line 6 requires the first borrow of `a` all the way to the
test. On entry to the block that need ends. There is another
use of **the name** on line 6, after another assignment. There
is no use of **this value** before the assignment.

An assignment can have a much less local effect. In
[two](68/two_intervals.rs), uncomment line 16.

* Rust rejects the program at the update of `a` on line 13.
* On the only visit to line 13, `p` points to `b` and `t`
  points to `z`.
* Keep the proposed read. Replacing `t = p` by `t = &z`
  suffices to make the update legal. So does deleting
  `read(t)`. So does making the inner block unconditional.

A proof by examining each address that can arrive at the read
would miss the reason. Even the single interval argument of
[67](67-carriers.md) would miss it.

## Rule and statement

Keep the language of 67, replacing its second clause by the
ordinary rule for assignment. Any named reference, including a
parameter, can be assigned again wherever Rust permits it.
Use exactly the same operands and adjustments as at a first
assignment. Include self-assignment, a right side mentioning
the old value, and assignments within and from a choice. A
write through a mutable reference is still a write of the
ground type. Keep the remaining restrictions of 67 on
expressions, types, calls, tails and control, and its bounds.
In particular the types have no nested stored references or
explicit relations between input lifetimes.

Under the compilation, insertion, control and rendering
hypotheses of 19, 36, 43 and 67, the six conclusions continue
to hold. Here are the new cases. All identifications of a
definition below include its visit, or a prefix known to be
common. The edition is 2024. A word includes the selected
entrances of [22](22-match.md), even if the condition is
constant.

## A · When is it the same reference?

For a slot `x` on a word order its definitions by evaluation.
Each installation at entry or by a write creates a receipt.
A declaration without an initializer starts an empty interval.
Immediately **before** an operation take the latest preceding
definition. During a move remember its identity but remove
the value. At a mention the interval therefore has one of
three witnesses, its present receipt, its former receipt or
its empty declaration. A definition stops the interval even
if it installs the same address.

The induction of 67 now has a replacement case. Evaluate the
operand fully. All uses up to the store have the incoming
definition unless the operand itself changed it. In that
case the argument applies to the latest definition at each
use. An operand saved earlier keeps its own source receipt.
In [previous](68/changed_base.rs) the store on line 35
changes `p`, while the final delivery on that arm still comes
from `old`. The intermediate assignment cannot redirect the
saved operand. The result of a choice reaches the assignment
after the closes and the join as in [29](29-receipts.md).
An explicit reborrow or an adjustment has its own checked
transfer. Only the store changes the definition in the
receiving slot. In particular in `p = &mut *p` the `p` on
the right has the old receipt.

Following the actual transfers backwards strictly decreases
the event number. Thus on each word this rule recovers the
unique origin, reborrow chain and ground object, including
the object denoted by a parameter on entry. Replacement of a
pointer changes no object contents. A subsequent update
through an earlier derived pointer changes the original
object. A store through the new one uses its own chain. This
also proves the version rule for loads and for pointer
arguments to a call, using the effects of 19 on the objects.

## C · Two boundaries of a reborrow

Retain the declaration graph of 67. Write `x → y` when an
address transfer from `x` to `y` constrains their lifetimes.
Take the union over all assignments in the whole body. For a
fixed word seed each declaration with the loans along **all**
its actual receipts and close under the edges. Write `P(x)`
for the resulting set. The least solution is exactly the
image along finite paths, by induction on path length in one
direction and closure of the image in the other. The
declaration graph can have cycles even on a straight line.

For each definition of `x` separately, include the interval
from just after the definition through its last requirement,
for every member of `P(x)`. Use the liveness lemma of 67
between successive definitions. More explicitly, going
backwards, an incoming need at an operation holds if the
operation uses the incoming value or lifetime, or if some
successor needs it and the operation does not define `x`.
A simultaneous use and definition satisfies the first clause.
A use off the word contributes through the last common
dispatch if it reaches the same incoming definition there.
Conversely such a dispatch and continuation supply the use.
This proves the interval description even for mentions after
a move and before a first assignment. Include the saved
operands of 67 from production to consumption.

**Inputs.** If `i ∈ P(x)` for an input `x`, require the
lifetime through return. The type of the parameter has an
incoming lifetime whose extent includes the whole function.
An assignment can constrain an issue to that lifetime, even
on an arm other than the one generating the demand for the
parameter. In [longer](68/caller_lifetime.rs) the loan through
`p` on line 28 reaches the lifetime of `p` via `r` and the
assignment on line 30. The requirement holds on the skip too.
Here the clause is necessary even without a single further
use. In this language an issue reaching an input must be
derived from that input. A ground local cannot outlive the
caller. Distinct elided input lifetimes have no such outlives
assumption, a literal contributes no issue, and a reborrow
through a shared reference that merely copies it contributes
no fresh issue. The instruction test below checks the whole
set, including private issues.

**Restriction.** For an issue `i` generated on this word
find the right endpoint `U` of uninterrupted demand from
generation exactly as in 67. Keep `U`. For a loan of `*p`,
also take the first replacement of that receipt of `p` or
its storage end, whichever comes first. At a replacement at
or before `U`, end the restriction on `*p` at that store.
At an earlier storage end use [70](70-pointers.md). With
neither event leave the end at `U`. This is the early removal
by absence of demand followed by the primary effect of the
writing instruction. A generated loan removed by that very
instruction still has a generation and an end. A shallow
assignment to the base does not access the old referent. No
subsequent use through that base has the old receipt. An
ancestor on the actual trail has its own interval and its
own base.

Thus at line 4 in [new_address](68/changed_base.rs) the
restriction on `p` ceases. The borrow of the object through
it is needed by `q` until line 5. Further, because `p`
received both initial loans and supplies `q`, the later uses
of `p` and `q` can require **both** original objects. On
line 5 neither `a` nor `b` admits an independent read. Both
do immediately after line 6. Only `b` is reached by the
store on line 6. The line about a borrow dates demand on
the object. The end on the base at reassignment says exactly
which restriction ceases.

For actual usability take the first incompatible operation
on each link of the actual chain, ignoring operations through
a base after its replacement. Include loss of a ground owner
and distinguish reservation and activation as in 19.
Intersect this test with the interval in which the receipt
is available. Before the first obstacle each link can
extend, since there is no incompatible operation on it.
Afterwards any extension from that generation on the actual
chain would cross the obstacle. Payment of the restriction
on a base by replacement does not invalidate a derived
address. The [source sweep](../src/steps/values/carriers.rs)
therefore retires pending conflicts for that base and retains
every earlier hit. Each receipt has its own possible first
loss. This argument concerns its actual chain. An extra
obstruction to use through the declaration graph is possible
even with no such loss.

## B · One edit, several intervals

Use the independent edits of [19](19-answers.md) with the
same well-typed operand, lookup and unchanged continuation
hypotheses as 67. In particular a proposed assignment asks
about the left side given an independent right side of
sufficient lifetime. A replacement of `p` requires the right
to write the binding. It does not require use of the old
address. Any through restriction on the old address is
removed, and any needs of other pointers still have their
old chains. A fresh replacement supplies no new edge joining
two old declarations. The other straight tests, including
mutability, lookup, subsequent need of a moved value, and
conflict with existing restrictions, apply to the current
receipts. Keep the intersection over all arrivals.

Now suppose those tests permit reading `x` at break `g`.
Each use under consideration requires at least the incoming
lifetime of `x` there. We must still check whether it changes
the answer about some issue `i ∈ P(x)` on any word `v`. Keep
events, dispatch entrances, statement breaks and closes in
their established order, even at the same event count.

**Added demand lemma.** Consider every word `w` visiting `g`.
Take the following contributions to `v`.

1. If `v = w`, take the interval `(d,g]` from the definition
   `d` reaching the proposed use.
2. Otherwise take their first differing arm. If the dispatch
   precedes `g` on `w` and its incoming definition `d` of `x`
   still reaches `g` on `w`, take `(d,e]`, where `e` is the
   selected entrance on `v`.

Include these intervals even on a word that itself visits
`g` with a different definition. Their union with the original
demand is exactly the new demand. Indeed backwards
propagation stops precisely at definitions. The part of a
backwards path on the word extends to the insertion itself
or to a dispatch whose other continuation reaches it. In the
latter case concatenate the prefix and the witnessing
continuation to obtain `w`. The first divergence gives exactly
the required endpoint. A common portion after reconvergence
is accounted for by continuing on the word up to the edit
or a later divergence. Conversely every listed interval has
the given propagation path. This proves both inclusions,
using the control correspondence of 22 for candidate edges.
In particular it is insufficient to inspect the address
selected at `g` on `v`.

For each definition keep its latest endpoint. In order of
definition the intervals are strictly separated. An endpoint
for one definition falls before the next installation, since
a competing dispatch must still have that definition on the
common prefix. The argument also applies if the next
installation is the first operation on a selected arm.

**Conflict lemma.** Fix the first incompatible operation `C`
of `i` as in C above. Only an incompatibility through the
same base before its replacement counts. If this operation
exists, take the complement of old demand from generation
through `C`, written as maximal holes `(l,r]`. It is
nonempty, by acceptance of the original program and
uninterrupted propagation up to the first uncovered point.
Then the added use makes `i` conflict at `C` exactly when

```text
for every hole (l,r] there is an added (d,e] with d ≤ l and r ≤ e.
```

Sufficiency follows by coverage. For necessity a later
generation of this issue is impossible and every missing
point is needed. A hole crossing two separated additions
would contain an uncovered point between them. Hence one
addition must cover each whole hole. Failure to reach `C`
also precludes reaching any later conflicting operation.

The [source test](../src/steps/values/choices/edits.rs)
computes the holes by extending the covered prefix of 67
and recording each next uncovered stretch. Process additions
in order of birth. If the next one starts past the left
endpoint of the first remaining hole, that hole cannot be
covered. Otherwise discharge every consecutive hole ending
within this addition. Once a single hole remains after the
last addition, this issue cannot give the objection.

**At the proposed action itself.** The exceptional case of
67 is still possible. An exclusive loan through `x` can
reach `x` in the declaration graph. If generated earlier
through the receipt reaching the edit, the added interval
contains that generation and keeps the loan to the proposed
use, which conflicts with it. If it used a different receipt,
the intervening definition removed the restriction. A
shared reborrow through a mutable reference cannot flow back
to the mutable type in this language. The remaining
incompatibilities at the use are the mode tests of 19.
This exhausts the possible first conflicts. An existing
incompatible operation and a conflict at the proposed use
both forbid every mode requiring this lifetime. For an
objection use the least witnessing visit and issue as in 67.

In `two` consider the word taking the outer else and the
inner if. Its proposed use contributes from line 11 to
line 16. The skip of the inner block also contributes, from
line 4 through the inner test. The use of `t` on line 12
bridges these demands since `p → t` on line 7. Thus there
is no uncovered point before line 13. Removing either
addition or the bridge leaves a hole. The three edits at
the beginning remove respectively the edge supplying the
bridge, the demand supplying it, and the competing interval.
In [one](68/two_intervals.rs) the intervening copy suffices
even without a choice. The test is required on a singleton
family too.

## D1 · An independent instruction check

Keep the control, occurrence and cut checks of 67, including
the [switch rule](68-entrances.md). Use the actual variables
of the analysis MIR.

* Order [definitions](../src/steps/replay/loans/definitions.rs)
  of each local by the length of the instruction prefix
  through the primary effect. Immediately before instruction
  `j`, with `j` instructions already executed, select the last
  length at most `j`. A simultaneous use and definition
  therefore sees the preceding value. Verify the operand,
  actual private transfers, adjustments and complete region
  path of **each** definition. Increased prefix lengths,
  increasing public receipts on reinstallation and identity
  of the destination region are checked. Compare the
  instruction inventory by occurrence. An old path cannot
  discharge a second transfer.
* Count all uses, definitions, drops and control edges against
  the [input relations](../src/steps/replay/loans/relations.rs).
  Seed at actual uses, including ones that also assign.
  Propagate to predecessors that do not define that local.
  Check contiguity separately within every definition's
  interval. Repeat the value test without bare mentions.
  Every byte of a competing use on a departing edge must
  have the corresponding instruction use before the next
  definition. Keep the test of empty declarations from 67.
* Propagate the compiler's loan indices over all components
  of the actual region graph. For each definition compare
  the whole result with the image of the compiler's
  transfers, and require the actual supplier trail inside it.
  Require the union reaching universal regions to equal
  exactly the issues flowing to the appropriate input
  locals. Check the tie to a universal component and
  uniqueness of the input for each such issue. This includes
  the private loans. Independently propagate reachability
  of a universal region back over the component graph to
  find **declarations** requiring a caller lifetime, even
  without a local loan.
* In [the walk](../src/steps/replay/loans.rs) form demand
  from the live locals, calls, private storage and universal
  requirements. Follow generation and continued inclusion
  independently of primary kills. A primary kill through
  a reassigned pointer must have the actual `loan_killed_at`
  fact at the Mid of the first overwriting instruction.
  Compare the entire set after each early and primary effect
  with Rust's `Borrows` analysis and compare the unions of
  arrivals as in 67. This proves both the restriction boundary
  and the possibly later end of object demand. On Return,
  a remaining visible issue needs the input witness. Keep
  the actual terminal set. The account ends the obligation
  at the return boundary, without inventing an earlier
  disappearance. Check the exact suffix of parameter
  retirements there, where there is no successor edge.
* For [extra uses](../src/steps/replay/loans/edits.rs)
  propagate bits backwards over the compiler's whole
  Start and Mid graph, stopping at defining Mid points.
  One component of this simultaneous solution is the
  ordinary reachability solution for the corresponding use,
  by distributivity. This time several disjoint portions of
  a single walk can be marked. Require the bit at **every**
  missing Start through the first invalidation, also tested
  against the base's primary kill. At the added access itself
  require the identity of the reaching receipt for a
  returning exclusive loan. Between checked positions the
  projection argument of 67 applies separately from each
  definition. It yields exactly the union in the added
  demand lemma. No source interval or hole is an input to
  this check.

The equality is of the complete accounts on corresponding
words, including unprinted causes and refusals. In
[particular](../src/steps/replay/loans/relations.rs)
removing the one primary kill fails even with the original
region solution and the correct instruction supplied.

## D2 · Reconstructing the claims

Use the [basis of 43](../src/steps/audit/contract/basis.rs).
Only syntax, operations, positions and the proposed word
enter this derivation. In particular neither reader supplies
the declaration graph, the identity of a keeper, an end date
or the answer about the insertion.

1. Independently trace deliveries and object contents
   forwards. For each declaration seek all predecessor
   declarations from the assignments of all words. Mark on
   first visit. This gives exactly the possible seeds in C
   and terminates even through cycles. The set visited from
   the mutable pointer inputs gives exactly the pointers
   whose lifetimes reach the caller.
2. Derive the [intervals](../src/steps/audit/contract/basis/coverage.rs)
   by receipt, including uses on continuations of a common
   prefix. Sweep their endpoints and keep the entire
   component at the issue. Locate any earlier loss of the
   base from **its** ordered changes. Separately scan the
   operations [backwards](../src/steps/audit/contract/basis/conflicts.rs)
   for the next conflicting accesses, clearing the information
   through a pointer at each assignment to it. Propagate
   earlier conflicts to children along actual parent links in
   increasing issue order. Compare every loss up to each
   receipt's next change, even one with no following break.
3. For [an additional use](../src/steps/audit/contract/basis/edits.rs)
   compare each word directly with every word visiting the
   break. Include each applicable interval of the lemma,
   retaining even redundant shorter ones. Merge with the old
   intervals by decreasing end. From `C` extend a covered
   suffix backwards. If an interval reaches the outstanding
   boundary, move that boundary to the earlier of it and the
   open start. If the next interval fails to reach it, every
   remaining end is too early. Thus the scan gets back to
   generation exactly in the conflict case of B. Require
   separately the test of conflict at the access. Intersect
   permissions, including the treatment of hidden names, and
   compare the full conclusions and their evidence.
4. At a break check the permission behind each offer against
   these derived answers, including each premise of a joined
   sentence. An assignment to a mutable reference whose
   lifetime reaches the caller receives the same treatment
   as an incoming parameter in 19. Keep the answer about the
   left side. Omit an invitation to try it. Compare
   `incoming`, `shorter` and `another_arm` in
   [this file](68/caller_lifetime.rs). Try `q = &mut y;`
   immediately before the use of `r`. Only `shorter` permits
   it. A value of sufficient lifetime works in all three.

**At generation.** In [later](112/at_generation.rs),
`q` receives a slice of `b` through `p`. Then `p` receives
a slice of `a`. Nothing copies that new address to `q`.
Yet the use of `q` on line 17 requires the lifetime of
`p`. Rust rejects moving `a` before the print and accepts
it immediately afterwards. In `other`, `q` takes its
slice from `b` directly. The same move before the print
works there.

A sweep by decreasing start reaches the interval for the
argument of `a.trim()` before the older interval for `q`.
Dating the issuing operand at that point would lose the
print. Every interval already open at generation overlaps
that operand. All such intervals start at generation for
this issue, so give each the right end of that whole
component, including any subsequent continuations. The
overlap proves reachability in one direction. In the
other, a demand beyond the first gap cannot contribute.
In `before` the print precedes the borrow. The earlier
interval ends too soon and adds nothing. The same rule
dates the first test crossed in `again` and the selected
borrow after a join in `earlier`.

A phrase with “until you assign it a new value” makes an
additional assertion. A move, missing initialization or
irreversible first conflict on an arrival stays an objection
to using the same receipt. A temporary through restriction
can disappear without a write. In `maybe` after line 14 the
joint answer forbids using `p` now and allows replacing it.
After `*q += 1` the very same two incoming values allow
reading through `p`. Use the permission sentence for a
through restriction in both the straight and joined cases.
The [sentence check](../src/steps/audit/speech/across.rs)
requires a loss for the “until” clause. A conflict caused
only by the proposed extension is stated about this use.

## E · Payment by receipt

Retain the incidences and the emission rules of 67. An
assignment has the one incoming action of its operand with
the [timing of 37](37-order.md). A reborrow through a
pointer has its own issue. Count even an issue whose base
is overwritten at the same assignment. In addition to the
old forms of payment there are now the following possibilities.

* For a restriction removed by replacement give the
  declaration, issue and assignment at the pointer. This
  explains the change of permission there. The final use
  reached through another name can occur later.
* For the remaining restriction from an input lifetime
  give the issue, parameter and terminal boundary. The
  parameter has an obligation even on a skip. An end
  already paid at storage or reassignment cannot also
  receive this payment.

These cases and the earlier ones are exhaustive and disjoint
by the first removal rule in C and the terminal test of D1.
Count by issue on the generating word. Shared transfers of
an address need no second issue.

A last-use reason naming `x` must concern the **correct
value**. If `x` can receive a new value, determine its next
assignment over the continuations of this end. With one
first assignment common to the continuations, cite the
actual token. With differing continuations refer to this
value. With none, the old last-use wording is valid.
The [writer](../src/steps/page/branch/table/consequences.rs) sweeps later
writes backwards and groups their first sites at the end.
The [reader](../src/steps/audit/contract/loans.rs) checks
common prefixes and searches forwards from the boundary on
each continuation. At a dispatch the selecting edge belongs
to the prefix. A continuation past the same occurrence is
available after any incoming prefix reaching it by the
structured control lemma. Thus collecting next assignments
by occurrence gives the same set. The receipt rule precludes
a use before that assignment on any such continuation.
The claim about `best` links the use on the competing
continuation and the new assignment on this one.

## F · Reading the next value

Restrict to a word by the masks of [34](34-joins.md).
Within a column order the receiving dots, excluding stores
through it. They delimit the receipts. A loss has a date
within its own receipt. In particular the dashed or missing
stroke of one receipt cannot invalidate a later one. Each
transfer, return and restriction is read with the links and
supports of 67.

Two cases distinguish an event from a height. In
[second](68/repeated_borrow.rs), the borrow that first
conflicts with the old receipt is exactly the operand that
installs the new one. There is no open stretch to mark
invalid. In `one_row` the two events are separate despite
having the same line number. They must have different
heights. The [writer](../src/steps/page/layout.rs) tests
the payment of the receiving action. The
[page reader](../src/steps/audit/tracks.rs) works backwards
from each following receipt. Require a strictly earlier
loss, except for equality with the **same** conflicting
action identified as the input of the next write at the
receiver's dot. Require strictly increasing receipt heights
throughout. Until the individual end marks have been passed,
even the initial short connection after a replacement owes
the outstanding restriction strokes.

This gives the inverse on the public statements. On an
unselected arrival at a partial payment the old state still
contributes to the common column. Recover a line only at
its actual insertion rows, where it states the intersection
over all visits. Reading successive definitions is also
necessary in the [public edit test](../../rustviz-lib/tests/common/page/loans.rs).
In particular following the source of a self-transfer at its
own receiving height would create a spurious cycle. The
supplying receipt strictly precedes it. The tests exercise
the resulting answers with ordinary Rust statements in
addition to checking the visible links.

## Scope

The bounds of 67 already count **every** definition, every
visit and the height. The additional prefixes per insertion
on one word are bounded by the number of words reaching it,
at most 64, and by the number of definitions after retaining
only the last endpoint per definition. Membership and
reachability searches visit finitely many vertices and
edges, once per seed by marking, independently of the order
of assignments in a cycle. The instruction tests can group
independent queries in bit vectors. The existing page,
incidence and walk limits still apply per function.

The proof uses the compiler interface and transfer,
vocabulary, control and layout premises of the cited steps.
[Positive evidence](receipts.rs), [page examples](page/receipts.rs)
and [altered histories](../src/steps/audit/tests/paths.rs)
test the implementation. In particular the last tests
change both histories alike. One deletes a loss entirely
hidden by the receiving action. Another deletes the only
objection to an edited use on each of three visits. Agreement
between the histories alone would accept both changes.

## Two distinct tests of the reason

Consider [earlier and later](68/still_points.rs). At the
comment, `q` still points to `a`. It has never pointed to
`b`. The print borrowed `a` immutably. That first obstacle
on the actual chain is enough to rule out a use. The
[installed reader](../../rustviz-lib/tests/common/page/loans.rs)
must still follow the transfers up to this position, on
each visit separately, to check that precise assertion.

Adding the use gives **two** errors, since the transfer
from `p` to `q` also requires the lifetime of the second
borrow on `p`. That is another effect of the proposed
use. It supplies no evidence that `q` ever pointed to `b`.
It cannot pay for a missing conflict on `a`. The extra
diagnostic can occur before or after the one justifying
the printed reason. Both orders occur in these examples.
The insertion test still demands all the original codes,
obstructions and links, including the alternatives at a
single access described in [68](68-releases.md).

For an additional diagnostic off the actual chain, read
the same transfers as relations between declarations,
ignoring the order of installations. Stop at a ground
value. The new issue must occur among these predecessors.
Require its label, the intervening incompatible operation
and the later use, with the latter at the insertion.
Then give **only** this issuing place independent storage
of the same type. Require the control to compile. Restore
the insertion. Remove from the original diagnostics
exactly those attributed to this extra issue, translate
the remaining positions over the change of source, and
require equality with the control's diagnostics, including
each code, primary span, secondary span and label. This
[additional test](../../rustviz-lib/tests/common/page/loans/edits/alternatives.rs)
distinguishes a genuine effect on lifetime from a diagnostic
on an unrelated statement in the same program. No choice
of an extra issue can discharge a claim of actual loss.
The general justification is the declaration and receipt
argument above. The compiler comparisons are experiments
on the controls, including the two cases of an earlier
move in `tests/moved_ref_state.rs` and `tests/mutref_moved_on.rs`.
