# One address, several possible suppliers

At line 9 of [initials](67/two_strings.rs), `r` points to `a`
or `b`. Printing `r` is allowed. Changing either string just
before that print is forbidden. Changing both immediately after
it is allowed.

Now try line 14 of [answer](67/the_other_arm.rs). We can say
which string `r` points to. It is `b`. No change to `b`
intervenes. Even so, reading `r` here would cause a conflict
between the borrow of `a` on line 3 and the assignment on line 16.
**No visit to line 14 contains line 16.**

There are three different questions.

* What address arrived on this visit?
* Which loans does Rust consider possible at this point?
* What loans would a use here require, including at *other* points?

The first is a question about deliveries. The second needs both
generation and continued demand. The third can change the answer
to the second. Even knowing the entire set at the point is
insufficient for the third.

## Rule

Use [70](70-pointers.md) with [66](66-reads.md), including the
edition 2024 rules, occurrence and control correspondence of
[36](36-with-19.md). Change the restriction on definitions.

1. Allow an expression supplying a reference to a named binding
   to choose its result, with the same tail, block and nesting
   rules as for a value. The expression can be an initializer or
   supply an assignment to a still empty name. An arm can also
   contain the assignment itself. Apply the straight rules for
   references to the selected expression, including the implicit
   adjustments to a mutable argument of a known type.
2. Count installation of a parameter at entry. Require at most
   one installation per reference binding **on a visit**. Allow
   no installation, including on a visit to a lone wildcard that
   only mentions the place. Check each visit required by the
   borrow checker. There is no constant folding in this test.
3. Keep the result, operand and type restrictions on each
   straight piece. In particular this step has ground pointees,
   no stored references inside products, no reference result
   from a function, and no unfinished address argument carried
   through a dispatch. The old [two fresh
   borrows](28-fresh.md) are an example of the rule.

This includes local and incoming references, copies, moves,
reborrows through the result, several uses, a later choice,
further changes to the owners, and a different possible owner
at each of several stores through the same pointer. See
[the three addresses](67/which_address.rs), [another
choice](67/another_choice.rs) and [the incoming
objects](67/on_entry.rs). A local can cease to be available
without thereby disposing of a loan required by another name.

The written test in this version, superseded by
[68](68-receipts.md), keeps the union of installations on prefixes reaching the
current expression. Save that set at a decision, check every
arm starting there, and union the additions on return. A second
installation sees a member of the set exactly if some prefix
has installed the same binding. Concatenation is valid here
because the continuations of the expression are common and
there are no loops or early exits. A move removes no element.
Conversely every rejected pair has a witness prefix and hence
a complete visit. On the [instruction
side](../src/steps/lowered/transfers.rs) check the actual
definitions along each walk, including compiler temporaries.

## A · Correspondence at a delivery

Fix a word of the control tree. A name denotes a binding by its
declaration. A definition is local to this word. Distinguish
an empty declaration from a receipt, and both from a store
through the pointer. A receipt is an entry or the installation
of a particular operand.

Induct over evaluation with a destination, as in
[23](23-results.md) and [29](29-receipts.md). A choice passes
the destination to its selected arm. An initializer can deliver
to its own slot before the arm closes. Its final inspection
comes after the closes. An assignment can instead save an
operand in the arm and install it later. The saved object is
still a reference during that interval. The check follows the
full path through its unnamed carriers, including any reborrows.
A source token alone would lose the intermediate holder.
[From a block](67/carried_out.rs) gives examples of both
the intermediate base and the later use of the object.

For the actual delivery follow a read back to its reaching
receipt. Follow a borrow to its issue, and a reborrow to both
the issue and the earlier receipt. In the shared case, where
rustc only copies the reference, the check requires that copy.
This recursion terminates by decreasing event index. It yields
the actual obligations and the original object of a pointer,
including a literal or an incoming parameter. Even a sequence
of moves of an incoming pointer retains the original parameter
as the witness for “what `p` pointed to on entry”. The account
makes no claim of distinctness for two such objects.

For lifetime constraints take the second relation of
[66](66-edges.md). Use a graph on declarations with an edge
from every contributing reference to the receiver. Include
edges from *all* the arms, including transfers with no local
issue on their selected visit. On a word `v` seed each name
with the issues in its actual receipts on `v`. Write `Pᵥ(s)`
for the least family closed under inclusion along the edges.
Every member has a finite path from a seed. Inducting on path
length gives the converse. A cycle presents no difficulty
even though no evaluation can follow it in full.
[The two directions](67/two_directions.rs) exhibit such a cycle.

The lemma in 66 identifying the two sets for an installed slot
no longer applies. In `answer` one arm gives edges `p → r` and
`p → t`. On the other arm `r` receives `&b` and `t` receives
`&d`. Both sets of possible lifetime predecessors still include
the loan of `a`, even on that arm. Its generation is before the
dispatch. Conversely an issue written exclusively in the other
arm has no generation on this visit.

## C · Connected demand

Order the operations of one visit. Insert the selected entrance
immediately after each dispatch. The test can itself be a use.
Empty arms at the same event cut retain distinct written
boundaries. Keep the [ordinary
order](37-order.md) of breaks, transfers and closes, including
when a single instruction accounts for several events.

For each issue `i` collect the following intervals, open at
the defining operation and closed at the last requirement.

* For a reference definition of `s` use every `i ∈ Pᵥ(s)`.
  The right endpoint is the last use of this definition,
  including inspections, mentions and indirect accesses. Also
  consider each dispatch reached while this definition could
  still be needed by a continuation of that prefix. Take the
  latest endpoint. A dispatch contributes the entrance on
  this visit and the competing uses on the other visits.
  Omit an interval with no requirement.
* Extend a contributing operand from its production to the
  installation that consumes it. Include its issued loans
  and the lifetime predecessors of its source. A saved call
  input has the corresponding interval to completion. Include
  even an operand with no *actual* issue if its source has
  lifetime predecessors. Apply the private operand and formatting
  rules of [19](19-pointers.md) to these intervals.

**Liveness lemma.** A definition is required at a point of its
visit precisely when that point is in its interval. Backwards
from a use the requirement continues until the definition.
At a decision it reaches the test from any successor needing
that same incoming definition. Through the test, the prefix
of operations, including the numbering of prior definitions,
is identical on all continuations. Hence a use on such a
continuation contributes exactly to this prefix. Conversely,
if the use lies off the visit, take the first different arm.
Its dispatch contributes the required endpoint. A new
definition on the way to that use cuts the argument off.
A move affects availability. A later mention can still
require the lifetime, as in
[only_a_mention](67/carried_out.rs) on the arm that never
receives `q`. This proves the lemma both before and after a join.

**Loan lemma.** Start at the actual generation of `i`. Extend
the covered prefix as long as some interval for `i` overlaps
or touches it. Call the last point `U`. A requirement during
the defining operation of another carrier covers the open
endpoint of the latter. With the intervals sorted by start,
the first start beyond the current end leaves an uncovered
point which no remaining interval can supply. Induction on
this scan proves that `U` is exactly the last point of
uninterrupted demand. A later component does not generate
the loan again. It will matter in B.

Truncate the restriction at the end of storage of its base,
retaining `U` for the object as in 70. This step never
reinstalls a pointer on a word. Other incompatible actions
inside the uninterrupted interval are excluded by successful
borrow checking. On each word this gives the elementary
generation, early removal and storage effects of Rust's
analysis. Their union over arrivals is the may set. Indeed
each transfer on sets distributes over union, and every
propagating predecessor is covered by the control argument
of [22](22-match.md). A candidate edge may propagate a need
without giving a second execution of the operand.

At a break, keep all the intervals witnessing each surviving
restriction. A holder with that issue on its actual trail
can explain the borrowed address. The other witnesses are
lifetime demands. An empty or moved value cannot be named
as holding the address. In [the second function
here](67/tail_mention.rs) a later value use exists on only
one arm. The page says that `a` stays borrowed for `p`.
The more specific reason “because `p` is still used” requires
a later value use on every contributing visit.

## B · Can a new use connect the components?

Take the independent, well-typed insertions of
[19](19-answers.md) at the physical breaks of
[43](43-contract.md). Keep lookup, types, adjustments, later
code and control structure fixed. The answers concern ownership
and borrowing. They make no prediction about type inference
from an extra use before a first assignment.

Apply lookup, mutability, initialization, the first incompatible
action on the actual supplier trail, the existing restrictions
at the break, and any subsequent need for a moved value as in
70. For replacement of a pointer use the shallow write rule.
There is no new use of the prior value for that question.
At one written break take the intersection of these answers
over *all* arrivals. For example, an owner moved on one arm
and borrowed on another may admit neither reading nor assignment.
Keep the refusal of a read separate from a refusal to replace.

For any still admissible use of a reference `s` at `g` it
remains to check extensions **beyond the actual trail**. An
extra read, exclusive borrow, move or use of its referent
requires the lifetime of `s`. Each exercised operation has at
least that requirement. The short-lived result adds no edges
among the old carriers. Any extra incompatibility at the access
itself depends on the requested mode. This is the local test of
19, with the additional self-conflict below.

**One added interval.** On a word reaching `g` let `d` be
the definition used there, and put `e = g`. On another word
consider each dispatch with an alternative reaching `g`
from the same incoming definition, without an intervening
installation. Take the latest such entrance `e` and its
incoming `d`. With no such dispatch add nothing. The liveness
lemma gives the added interval `(d,e]` for each `i ∈ Pᵥ(s)`.
There is just one interval on this word. All the contributing
prefixes use the same definition by the installation rule.
The operands leading to the installation were already required
through it. No backward extension across the installation is
missing.

For a call through a pointer see [the table of later
actions](119-result-places.md#when-a-call-borrowed-through-a-pointer).
The place of a later move can differ from the one that the
result requires.

**First conflict.** For each such issue, keep the first
incompatible action `C` after generation, including the loss
of the ground owner. Use the reservation and activation test of
19. An earlier end of a pointer's storage removes the restriction
on that pointer's referent. It imposes no new restriction on
the lifetime of the referent. An ancestor has its own test.
By the private base argument of 19, the unnamed links offer no
further independent access. A later conflicting action could
only matter if this same loan first reached `C`. No second
generation of this occurrence is possible.

Suppose there is such a `C`. The old program passed, so there
is missing demand between `U` and `C`. Find the last
missing point `W` up to and including `C`. Start at `C`.
Scan the old intervals in decreasing order of their start.
Whenever an interval covers the current point, move to its
open left endpoint. This step skips only covered points.
After processing an interval, none already processed can
cover the new endpoint, even in a tie. Hence the final point
is `W`, and `U < W`. The exact test for a newly reached
conflict is

```text
d ≤ U     and     W ≤ e .
```

Necessity follows because the new interval must cover both
the first missing point after `U` and the last missing point
`W`. Conversely that one interval then covers every hole.
The suffix after `W`, possibly empty, was covered already.
This proves the test even if `C` lies *after* `g` or on
another arm.

In `answer` on the arm with the assignment to `a`, the
old contiguous demand ends at the return on line 11. A
disjoint demand for the same issue runs from installation of
`t` on 12 through the call on 19. Hence the last hole
before the assignment is at that installation. Use of `r`
just **above** 12 fails to reach it and is allowed. A use
on 14 contributes through the dispatch on 13, covers the
hole, and is refused. The region edge from the other
supplier of `r` and the later demand from `t` are both
essential.

**Conflict at the added access.** There may be no `C` at
all. The use of `s` can itself prolong an exclusive reborrow
through `s` if that issue reaches `s` in the lifetime graph.
On the visit to `g` its generation must precede `g` and
follow the definition of `s`. The added interval covers
the whole distance. Such a reborrow forbids even reading
through the base. In [opposite](67/two_directions.rs) the
edge `p → q` on one arm and `q → p` on the other suffice.
This explains both refusals after the join. A shallow
replacement of the mutable binding `p` is still possible.

These cases exhaust new conflicts. A new restriction at the
inserted access must be an extended loan on the accessed
place. A loan flowing back into its own source needs a path
back through the same reference type. On this domain an
immutable copy introduces no new loan on its source, a
shared reborrow of a mutable pointee cannot return an
exclusive address, and a reservation or formatting loan
cannot supply an installation. Thus such a cycle can only
bring back an exclusive reborrow. Any conflicting original
action is covered by the first-conflict argument. Conversely
each indicated refusal has a visit, an actual issue, an added
interval and a conflicting action or the inserted access
itself. A single such witness suffices for denial. A grant
requires the absence of a witness on every word.

## D1 · Reading instructions

The [instruction reader](../src/steps/replay/mod.rs) takes
the declared bindings and the pinned compiler's body. It
constructs the walks and the events of each walk before
comparing with the proposal. The following checks are
additional to the operand, cut, call, drop and transition
correspondences of 19 and 36.

* Enumerate reference definitions by location and operand
  on each walk. Reconcile the enumeration with the complete
  carrier construction, including private assignments.
  Recover the actual path and require the constraints
  witnessing each immediate step. Compare its indices as
  a subset of the full set. Use [the two graph
  calculations](66-edges.md) for equality of the full sets,
  including the local of an uninstalled binding. Such a
  binding can be missing from the actual carrier map.
  No issued loan may reach a universal region.
* In [the location
  pass](../src/steps/replay/loans.rs), image every live
  local under the full relation. Include the formal inputs
  and the private packaging intervals. For each issuance
  keep a bit until the first location without requirement.
  Separately apply storage deaths. Compare both before
  and after each primary effect with Rust's loan transfer
  on that walk. Check the activation phase. Record the
  primary sets, including private loans, for comparison of
  their unions with the compiler dataflow solution. Only
  then project to visible issues. An early removal and a
  primary kill have different dates. The positive use
  witnesses at a dispatch are recovered as in 70.
* The [additional liveness
  pass](../src/steps/replay/loans/edits.rs) retains **every**
  missing instruction point up to the first invalidation as
  recovered from the borrow checker's input. For an insertion
  before a location, start at each incoming predecessor of its
  Start. On an edge, start at the Mid of its predecessor
  terminator. Propagate backwards on the compiler point graph
  stopping at the local's definitions. Include imaginary
  edges. One bit per proposed insertion computes the same
  reachability as separate searches since union and stopping
  distribute over the bit projections. Refuse if the bit
  covers *all* missing points for one issue or if the added
  access meets a returning exclusive loan. Keep the witness
  of least visit and then least issue. Compare the whole
  answer, even the witness of a refusal.

The projection from this test to B uses the checked correspondence
of the cuts. Between successive operations there is no
unaccounted definition, use or conflict. Any positions filled
in there by the extra local liveness lie on the same predecessor
search until a defining Mid. For a switch use the competing
uses on the successor side, including the candidate paths of
22. A private operand cannot span a dispatch. Thus the
additional live points project to the intervals of B. The
instruction test does not depend on finding a first and last
hole in the source order.

## D2 · A separate test of the answers

Start with the [basis](../src/steps/audit/contract/basis.rs)
of 43, on the compiler walks. Check each prefix at a test
for identical operations and positions. Reconstruct reaching
definitions, uses by name and uses of values separately.
[Trace each demand](../src/steps/audit/contract/basis/family.rs)
by searching the predecessors of the receiving slot over
all visits and following actual receipts on the current one.
Require the exact competing uses on the latest dispatch.
An argument keeps its own operand and completion. A holder
with no actual path must have positive lifetime evidence.

For an added use start with the
[conflict](../src/steps/audit/contract/basis/edits.rs). Find
the cut on a visiting word. On another word compare against
every visiting word and take the last possible first divergence.
Test the definition against that endpoint. Merge the proposed
interval into the original intervals ordered by decreasing
*end*. Starting at the conflicting operation, extend the
suffix of covered points backwards while possible. After any
prefix of this scan the frontier is the earliest endpoint
still owed. If the next end is below it, all remaining ends
are below it too. Thus the scan reaches generation exactly
in the conflict case of B. Test the proposed access itself
as well. Require all components of the answer including the
witness visit. In particular no code for a present loss can
stand in for a conflict caused by a newly extended lifetime.

Now require each recovered premise to contribute to
[one conclusion](../src/steps/audit/contract/conclusion.rs)
at the written break. The subjects of the qualifiers matter.

* An address alternative has an actual supplying visit.
  Every usable incoming address contributes. A surviving
  address can be one of several even when all have the
  same type.
* A keeper is named without qualification only if present
  on every arrival. The access, binding or referent and
  kind of demand must agree. Account also for the last
  restriction on each visit, before coalescing equal dates.
* A first obstruction can justify refusal on a single visit.
  Its verb describes the **action**. In
  [different](67/after_both.rs) the update of `a` on 10 and
  read of `b` on 11 are both certain. Each rules out a
  different incoming value of `r`. Conjoin certain actions,
  giving each subject its own date. For the same verb,
  “`a` was read on L20, `b` on L21, and `c` on L22”
  applies that verb to all three. A conditional action can
  instead be one of an exhaustive list of alternatives.
  A proper subset without an exhaustive alternative needs
  “may”. For a certainty the writer collects visits to
  the actual operation. The reader excludes every competing
  arm enclosing its source site, relative to the arrivals
  at this question. The operation and its site have already
  been related by A. In particular the *row* of an assignment
  cannot decide that it has already happened.

For an actual loss link the declaration of the base, its
issue and the incompatible occurrence. Retain every distinct
triple even when the same issue has two first conflicts.
For the additional objection of B give the one sufficient
triple or the pair ending at the issue itself. Read
[the text](../src/steps/audit/speech/across.rs) and the
indices in the serialized item. A link shared by two triples
can have one range in the dictionary and must occur in both
positions in the sentence.

## E · Which visits owe an end?

Index the finite obligations by occurrence and visit. Factor
ordinary actions at their common sites. For instance if a
calculation needs a read dot on one visit the read took place
on every visit to that operand. Apply [the rule of
66](66-reads.md). Charge the consequences only to the
receipts affected. Reserve a combined direct argument and
return only with the checked intervening interval of 36 on
every crossing. Keep the exact destruction subsets of 56.

A release is different. Key it by the **particular issue**
and the end occurrence. Retain the holder, sites and kind of
payment. A given issue has exactly one end per generating
visit by C, possibly at storage or as part of another mark.
Separate a lifetime-only end on an owner's dot from a transfer
from the actual holder. In a run at storage, group identical
consequences, carry the actual sets of visits, count all the
ends and union the links. An alternative object needs a
supplier on that visit. One closing dot can therefore explain
why `a` or `b` stays borrowed for `q` without claiming two
live mutable addresses on either visit.

For a [run of
releases](../src/steps/page/branch/table/payments.rs) between
ordinary actions, take the union of the precedence relations
on each contributing word. The result is acyclic.

1. There is a linear extension of the underlying operation
   order. Concatenate the test, arm bodies in written order
   and continuation, recursively, with the normal order of
   evaluation within each. Restricting to a word removes
   the bodies of its unselected arms. End occurrences inherit
   this order.
2. At a tie the edges from children to actual parents of
   issues on all visits still admit one postorder. A parent
   precedes its child strictly in the above evaluation order.
   This uses actual parents, never the circular constraints
   of A. Use a [single
   ranking](../src/steps/page/branch/order.rs) and project
   it on each visit. Different explanations of the same issue
   at the very same end have disjoint supports. No word
   orders two of those explanations.

Thus all the nodes can be taken, with precisely the required
projection onto each visit. For two direct shared alternatives
and just their common final call the compact pair of tips
from 28 is still available. The check requires both payments
and the common stem. That shortcut concerns layout only.

The [reader of the
payments](../src/steps/audit/marks/branch/family/payments.rs)
starts instead from each owner's ordered changes. Partition by
the normalized obligation and all the links before the final
qualifier. Require an exact mask on the payment, both endpoints
when present, and one occurrence per member. Check the
qualified claim against the partition. In particular “this
borrow ends here” speaks of the linked issue. A reason naming
a last reader in one alternative needs “In this branch” or
“In this arm” when a later source line on a competing
[visit](68-here.md) still uses that name. No condition
is repeated in the sentence.

**The extra clause has a different extent.** Subtract all
ends at the operation before testing for a surviving borrow
of the same owner. When the payment has such a survivor, a
categorical “still borrowed” requires the same place to be
borrowed on **every arrival at the operation**, including
any arrival owing no such payment. In
[varies](67/both_choices.rs) on 14 the borrow of `a`
through `p` is paid only on the first arm. On every visit
paying it, `q` still borrows `a`. Yet the clause must say
“`a` may still be borrowed”. In `certain` on 28 the same
payment has the same support. This time `q` borrows `a`
on both visits. The writer
[intersects](../src/steps/page/branch/table/consequences.rs) active
places at corresponding operations. The reader checks
[the other arrivals](../src/steps/audit/marks/branch/family/remaining.rs)
directly from their issues and completions.

## F · Reading a common column

Follow the arms and the control keys of
[34](34-joins.md). At a partial payment there are two sets.
The dots and arrow have the support just proved in E.
The column through that height belongs to **all** visits
there. Update the individual states on the paying visits
and preserve the others. Take their meet for the outgoing
stroke. The [reader](../src/steps/audit/marks/branch.rs)
checks even those continuations with no operation at this
height. A `line` at a break always answers for its entire
set of arrivals. Following one branch with the pointer
cannot change that answer.

Project the visible obligations onto each word by these
incidences. The ordered endpoints and checked item lists
give the local changes, keeping a simultaneous run together
for the “still” test. The column, presence of a star and
linked place distinguish a change of the pointer from a
change through it. The membership tests for claims in D2
recover every address, active restriction and first
obstruction at the stated level of the vocabulary. Conversely
each ordinary site, payment, presence or absence of a line,
and control edge is charged on exactly that projection.
The checks on strokes, clipping, headings, hit areas,
offerable rows and hidden names of [43](43-contract.md)
and [59](59-names.md) still apply. This is uniqueness of
public content. It makes no assertion about recovering
compiler local numbers, deciding which arm runs, or
inferring the entire region solution from a tooltip.

## Finiteness and scope of the argument

Keep the bounds of 70 including 64 words and eight parallel
lanes. Extend the ancestry price of 19. For each reference
local count its definitions in the body, including a parameter
at entry. Add one to the width for each definition beyond
the first. Multiply by the number of reference locals, the
larger of instruction count and body height, and the number
of visits. Use saturating arithmetic and the same bound
of 1,200,000. Count before expanding walks. The
[listing check](../src/steps/audit/listing/cost.rs) counts
again by destination.

To see the need for this term, follow the predecessors of
a carrier over the body. With at most one incoming definition
per local this search is a chain, stopped on repetition.
Every additional distinct branch in the search needs a
distinct extra definition. Mark each visited local before
pursuing its predecessors. Thus there are at most one plus
the extra count of terminal sources. The mutable links on
all paths are charged to their definitions and intermediate
private links as in 19. This bounds the width of the possible
predecessors up to a constant factor, even with shared copies
in opposite orders. As before, a limit applies to the one
function and is checked independently of the drawings beside it.

The compiler interface, the position and edit hypotheses
of 19, the control correspondence of 36 and the linguistic
interpretation of the checked sentences are premises. The
proof concerns programs in the stated class on the pinned
compiler. It is a mathematical argument and a validation of
individual outputs. The
[refutations](../src/steps/audit/tests/paths.rs) include
changing both proposed and observed histories in exactly the
same way, changing the visit of a correct denial, and turning
a lifetime into a value use. These checks exercise the
premises and the implementation. They do not establish the
general result by enumeration.

### When one edit finds two reasons

An [additional public test](../../rustviz-lib/tests/rv3_issues.rs)
recovers the missing installation of `r` after each of the two
joins of [issue 1801](../tests/rv3_issues/1801_else_if_no_final_else_join_b.rs).
It checks the actual arrivals, incoming arrows and returns.
At each join an attempted read must get E0381.

There is a complication when one arrival has a move and
another lacks an installation, as in
[missing](67/alternative_loss.rs). The compiler gives priority
to a reaching move. Check E0382 against the marked moves.
Then [supply a fresh value](../../rustviz-lib/tests/common/page/loans/edits.rs)
of the same type in place of each of those moves, retaining
a read of the name there. Require this control to compile
and the same insertion in the control to give E0381 at the
inserted name. This checks both reasons. A single diagnostic
from the original edit could only confirm one.
