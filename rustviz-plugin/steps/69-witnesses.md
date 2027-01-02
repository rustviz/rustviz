# Who saw the borrow?

Try `show(first);` after L11 in [first_kept](69/first_kept.rs).
Rust refuses. The error names the immutable borrow of `b` on
L8. Yet one way to L11 never takes that borrow. Both facts
matter to the student.

> b may have been borrowed immutably on L8. Using first
> would make that borrow conflict with the call on L11, so
> you can’t use first here.

`first` still points to `a`. Its copy from `best` imposed a
constraint between their lifetimes. That constraint can
involve even a later value of `best`. See the
[declaration graph](68-receipts.md) for its precise domain.
Keep the functions, visits and ordinary questions of
[69](69-joined.md), including both alternatives of a literal
test. All positions below refer to the compiler's analysis.

## A–C · Occurrences and objections

Let `V` be the complete finite set of visits to the function.
Every event number is local to one visit. A *written* action
has a role and a source position. For an action `a` let
`V(a)` contain the visits performing that action. Count the
activation of a reserved receiver at completion of that call.
Use the installation to identify an assignment even if the
first incompatible operation on a visit is the preceding
drop. Retain the difference between reading and replacing
a value in an update. The position of a close is its brace.
These identifications follow [the date rule](19-rows.md).
Different operands on a single row remain distinct.

**Incidence lemma.** Each such action occurs once on exactly
the visits selecting its enclosing arms. Induct on the
accepted expressions. Operands required by an action all
complete on every ordinary visit of their enclosing operation.
A choice visits the subject, exactly one alternative, then
the common continuation. An installation of the result is in
the continuation even if a supplying move is inside an arm.
A drop owed only for an occupied destination cannot change
the incidence of that installation. The analogous statement
for a scope concerns the close, independently of its list of
destructions. This proves the claim, including for choices
with no named access in the subject. It uses the exclusion
of early departures and repetition.

Consider the additional use of slot `s` at written gap `g`.
Let `G` be the visits to `g`. Apply the
[conflict lemma](68-receipts.md) to a loan `i` on **each**
visit, retaining its first conflicting action `c` when the
additional use would reach it. Write `H(i,c)` for this set of
visits. A returning exclusive loan can instead conflict with
the proposed operation itself. In that case put `c = g`.
The following inclusions are generally strict.

```text
H(i,c) ⊆ V(i) ∩ V(c)
H(i,g) ⊆ V(i) ∩ G
```

The least visit and issue with a conflict still suffice to
choose an example. The [source](../src/steps/values/choices/edits.rs)
now continues looking for that same written issue on the
remaining visits. The [instruction reader](../src/steps/replay/loans/edits.rs)
retains the bit for this proposed edit when checking the
remaining watches against missing instruction locations.
The two tests are equivalent visit by visit by the added
demand lemma of 68. Hence gathering equal written pairs
yields exactly the same `H`. Each nonempty answer carries
the whole set for the selected example in `witnesses`. This
adds one machine word per objection. Only the former early
exit changes in either search. No new choice is expanded.

## D · Which domain pays for a sentence?

A proposed edit must be accepted on the entire family.
A single obstruction, even on a visit outside `G`, can
therefore prove a refusal. For a **statement about an
action** spoken to arrivals `D` the rule is different.

* A bare assertion of `a` requires `D ⊆ V(a)`.
* A possible `a` requires a nonempty proper intersection
  with `D`.
* An “or” over actions has the union of their supports.
  A conjunction requires each conjunct separately.
  In particular two possible subjects cannot share a
  predicate merely because the two verbs and dates agree.
* A disjoint action needs a different, explicit domain.

For example an assignment can take place on every visit
and be the first obstruction for just one incoming loan.
The assignment is certain. Its effect on a particular
reference may be conditional. In [which_borrow](69/which_borrow.rs)
one can vary the occurrence and the effect independently.

Use `D = G` for an ordinary question. A local statement such
as the mode of a transfer is owed and reconstructed on each
visit carrying that transfer. A combined statement about
alternatives is reconstructed from all those local premises,
as for [moves](68-picture.md), [holders](68-sentences.md)
and [payments](68-releases.md). A clause about a remaining
restriction also tests arrivals owing no return. In contrast,
a cited action can be outside the local premises altogether.
Give *each* such citation its declaration, role, place, date,
written occurrence and visits. Do this both for an actual
loss and for each end of a hypothetical conflict, on stretches
as well as at editable breaks. Only after collecting these
sets may the [writer](../src/steps/words/across.rs) group
identical reasons or collapse repeated dates.

The [operation table](../src/steps/page/branch/table/gaps.rs)
takes `V(a)` from the whole column of the cited operation.
For the independent check, reconstruct all the added
intervals from pairs of visits and work
[backwards](../src/steps/audit/contract/basis/edits.rs)
from the first barrier to the issue. Compare the recovered
obstructions by their full sites and actions. This check
has no access to the grouping of pairs in the history.
It compares even the unprinted bits of `H`. Then index the
[occurrences](../src/steps/audit/occurrences.rs) by operation
and token, independently of the payer and the chosen example.
Check each resulting set again by the incidence lemma. On
each common visit compare the cited cut with the insertion.
Both the order and the whole set must agree. A previous
optional action takes the past tense. A later one takes
the prospective form.

### A closed rule for sentences

There are three ways to discharge the obligation for a clause.
They cover the [claim language](../src/steps/words.rs).
The [inverse grammar](../src/steps/audit/speech.rs) has to
account for every constructor.

1. **Uniform premises.** For a local claim check its names,
   types, operands, rows and causes on the one visit. A local
   proof has domain and support both `{0}`. Copying this proof
   to a common mark requires the same premise on each visit.
   On a conditional payment these are the visits paying it.
   The [payment check](../src/steps/audit/marks/branch/family/payments.rs)
   recovers just that set before reading the qualification.
   The analogous check for destruction uses the visits with
   storage still occupied. A reported permission has the
   universal quantifier of the edit itself.
2. **Alternatives.** Recover the premises on every arrival
   first. For example, the move tokens named at a vacancy are
   the image of the vacant arrivals under the last move map.
   Their [occurrence set](71-refill.md) can be larger than
   this set of arrivals. Check coverage with the occurrences
   and the dates with the image. Equal dates may collapse
   only in the latter test. Apply this also to the targets of
   a reference, the dates of last uses and the sites of loans
   returned together. A list qualified by a preceding clause
   ranges over the arrivals satisfying that clause. In
   particular “until” describes the restrictions just named.
3. **Variable support.** Keep the pair `Coverage { arrivals,
   on }` whenever the choice of a verb depends on which
   arrivals supply a move, a keeper, a reader of a reservation
   or a remaining restriction. For a cited act intersect its
   incidence set with the chosen audience. The
   [conclusion check](../src/steps/audit/contract/conclusion.rs)
   enumerates the actual visit numbers, including holes at
   an inner join. It compares the whole pair for each keeper
   even in a conjunction. For a return, use
   [corresponding cuts](../src/steps/audit/marks/branch/family/remaining.rs)
   to include the nonpaying arrivals when testing a surviving
   loan. The grammar requires a nonempty subset and admits
   the unqualified verb exactly at equality.

Consequently changing a proper subset to a different proper
subset fails even when the text is unchanged. Conversely,
changing just the verb fails even when the two copies of
the text on the page still agree. A new sentence with a
new fact needs an inverse case and an argument for one of
these rules. The compiler checks exhaustion of the cases.
The meaning of new English still needs a proof.

### A name for two payments on one row

Consider [two_inputs](69/two_inputs.rs). Both immutable
loans on L4 end at the same call. Their issue tokens are
distinct. The line numbers alone do not distinguish them.
Number the arguments inside the parentheses from one,
including constants. There are two questions.

* Which input borrows the place here? If two direct shared
  borrows of the same place supply this call, name each by
  its input. The written order is fixed before dispatch.
  This works whether the return fits on that dot or needs
  a separate one.
* Which inputs carry the loan that ends here? If two such
  loans of the same place end at the call, collect **all**
  positions carrying this one. For a separate return print
  the list only when that rule gives the same nonempty list
  on every visit paying it. A narrower arrow can inherit
  that statement by inclusion. A variation in the set of
  operands disallows the list even if the last operand is
  always the same.

### The receiver and the written list

In [methods](106/method_inputs.rs), `g.two(&a, &a)` and
`P::two(&g, &a, &a)` have the same definition and three
operands each. The two uses of a belong to arguments 1 and
2 on L11, 2 and 3 on L12. In `g.one(&g)` only the latter
use of g is an argument. Say “as its receiver” and “for
its argument”. In `s.push_str(p)` both ending loans arrive
in the sole argument. Neither is argument 2.

Leave evaluation, lifetime requirements and the order of
returns in operand coordinates. In the [written program](../src/steps/written.rs)
a dot call has one receiver followed by exactly the written
arguments. The [page](../src/steps/page/branch/table/packing.rs)
applies this rule to both questions above. The receiver,
the sole argument and the numbered arguments have distinct
names. The map from operands to these roles is injective
within an invocation. Thus it commutes with taking the
ordered set of inputs carrying one loan. Apply it to each
visit before testing agreement.

The [page check](../src/steps/audit/contract/basis/blocks/calls.rs)
uses the compiler's source spans. In a path call all operands
follow the path. In a method call only the receiver precedes
the name. Both have checked operand lists including the
receiver when present. A subscript has its own operation.
The [installed check](../../rustviz-lib/tests/common/page/dates.rs)
parses the program again, locating the linked token in
either the receiver or one of the parenthesized expressions.

### Names in a format string

A format string has its own numbering conventions. Two
earlier loans can be needed even for `println!("{p}{q}")`.
Describe these [returns](69/same_return.rs) by the names
being formatted. Read them in order of argument evaluation,
counting each declaration once. All operands are whole
variables in the admitted formatting language. Between
them no reassignment can intervene. Thus every occurrence
of a particular declaration in that invocation needs
the same earlier loans. This justifies collapsing repeated
names even when a placeholder is repeated or reordered.
The formatter's direct loan of each variable is a separate
operation with its own link.

On each visit the [table](../src/steps/page/branch/table/packing.rs)
follows the actual address of each saved operand back
through its loans. The [checker](../src/steps/audit/contract/loans.rs)
starts with the ending loan, locates every operand charged
to it by an actual transfer and reads the positions from
the instruction for the call. This is the inverse image of
the same relation. An obligation present only by lifetime
inclusion cannot supply a position. A copy can give two
positions for one loan. A written input appears only once
in argument order. Thus the printed numbers identify exactly
the linked inputs. The [installed check](../../rustviz-lib/tests/common/page/dates.rs)
finds each link in the corresponding argument expression of
the parsed program. For formatting it checks the spellings
of the linked names against the list. The plugin also
checks their declaration indices.

## E · An action on the other arm

Suppose `V(c)` and `G` are disjoint. There is a unique choice
`F` with the proposed use in one arm and `c` in another.
Indeed their enclosing choices agree to their first
incompatible selections. Without an incompatibility the
two selections could be extended to one complete visit.
Below that choice no choice of one arm is on the other.
Let `D` now be **all** entrances of the sibling containing
`c`. Say “where” and qualify `c` relative to `D`. An inner
choice can make it optional there too.

Why can a use affect that arm at all? On a visit witnessing
the objection, the added demand reaches at most the common
dispatch. Later demand on the sibling must already be present.
The edit fills a hole through the common prefix so that
this previously disconnected demand can now carry the loan
to the conflict. In particular the issue must precede the
dispatch. An issue confined to the other arm could acquire
no such missing point. More generally, when the actions and
the gap can occur together the issue must precede the gap,
by the same upper bound on each added interval.

For the unqualified “would also keep”, require
`H(i,c) = V(c)`. Every prefix entering the sibling has an
extension reaching `c`, since all further choices selecting
`c` are available after that prefix. On each such extension
the edited demand for `i` now reaches `c`. Hence it already
holds at the entrance for every such prefix. If only a
proper nonempty subset supplies this connection, say
“could”. This last statement needs just a witness, and
does not claim that the other visits are free of conflicts.

Compare [three examples](69/another_arm.rs). In `changed`
both operations are certain in the sibling. Only one of
its two prefixes keeps the original loan. In `earlier` the
loan itself is conditional and a further choice controls
the move. In `every` either prefix can carry the loan into
the other branch. The assignment inside it is still optional.
In all three the answer to the edit is the same.

The writer ascends from the conflicting action to the
first enclosing split reached by the question. The reader
finds the unique partition with the two visit sets in
different classes. It requires the entire class containing
the obstacle and a witness for the selected pair. This
accounts for the second domain even in a nested `match`.

## F · Reading the assertion

Read each [clause](../src/steps/audit/speech/across.rs) against
its checked premises. Consume the subject, modal verb, action
and dates before accepting “that borrow” or “that”. Require
the sibling clause exactly in the disjoint case. The last
sentence gives the definite refusal. A possible reassignment
of the reference is a separate permission. The ordered links
still identify the subject, the borrowed place, the issue
and, when present, the first conflicting operation. Thus the
page identifies the asserted reason and its quantifiers. It
does not promise to print the private list of every proof of
the refusal.

[Alterations](../src/steps/audit/tests/paths.rs) change a
single quantifier, exchange the two domains or add one visit
to `H` in both histories at once. The
[installed reader](../../rustviz-lib/tests/common/page/loans/extension.rs)
has just the program and panels. It reads the labels of the
legs and the containing arms of each linked token in the
source. It checks the two action domains, and necessary
conditions on the connection, even if the two copies of the
text agree. The full check of `H` belongs to the three readings
before publication. The [edit tests](../../rustviz-lib/tests/common/page/loans/edits.rs)
ask rustc about the use itself.

### When rustc marks a different use

In [change](69/connected.rs) the copy into `r` precedes
the change to `p`. The read on L10 propagates demand for
both loans of `p` from its new receipt. There is a hole
before that receipt. Reading `r` on L6 would fill it on
the common prefix. This would connect the first loan to
the assignment on the other branch. Reading `r` after L8
on that branch would require that very address as well.
For **both** edits rustc can mark the later demand on L10.
The word “later” in this diagnostic is relative to the
conflict. L10 can even precede the insertion.

The installed test for a loss checks the issue and the
conflicting operation on the actual edit. If the compiler
marks an existing demand, also require the same diagnosis
with a mark on the proposed use. A [control](../../rustviz-lib/tests/common/page/loans/edits/demand.rs)
checks that the named reference has the issue among its
lifetime predecessors. Give that name independent storage
of the stated type immediately before the statement of the
demand. Require this program to compile without the edit.
Repeat the edit, requiring every code, label and site to
agree up to displacement, with precisely that secondary
label now on the insertion. The control also has to work
when isolating alternative issues of the same place.
This is evidence about the conflict and the edit. The
visit sets are proved separately above.
