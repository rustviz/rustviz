# One reference before a choice

In [lesson](26/on_skip.rs) try borrowing `x` mutably just before
the test. Although the block can be skipped, Rust will refuse.
One continuation needs `r`. Follow the two dashed arrows back.
The left one starts at the call. The right one starts at the top
of the skip. Either way a mutable borrow works below the join.
Now try copying `r` before and after `push_str`. The first works.
The second would extend the original borrow through an exclusive
use of `x`.

## Rule and claim

Keep [25](25-calls.md). Add the following class up to renaming,
using [typed syntax](../src/steps/written/branches.rs). Use two
parameters `c: bool, mut x: String` in that order, unit result,
a fixed local `let r = &x;`, then `if c { A }` with optional
`else { B }`, then `C`. Each of `A`, `B` and `C` is independently
empty or one of

```rust
show(r);
take(x);
x.push_str("!");
```

Use the direct unit calls on `&String` and `String`, and the
inherent method with a string literal. Use the forms, types and
uniquely selected names of the earlier steps. The first two
callee names denote signatures. An annotation and parentheses
that leave these roles unchanged are immaterial. Include a final
unit choice. Count a skip separately from an empty else.

Of the 80 shapes, an empty suffix permits all 20 pairs. A final
`show` permits only empty or `show` on either side, six pairs.
A final `take` or `push_str` excludes `take` on either side,
twelve each. The arguments below concern all well-typed members
under the compiler, normal completion, edit and display premises
of [16](16-exclusive.md) and [21](21-if.md). In each, there are
two histories and one diagram. The histories and the reading of
that diagram agree on the issues, their ordinary ends, first
conflicts, moves, drops and answers at every offered break.

## A · Two directions at a test

Use [21's cuts](21-if.md) and ordered words. An issue at `&x` has
one receipt for the full slot, one destination `r` and one occurrence
before the split. A direct reservation in a method is separate,
even if several reservations concern that same receipt. Close
`r` before `x`. Apply 21's drop lemma to `x` alone. The reference,
its copies and the saved operands have no drop glue and own no
String. Every transfer of `x` ends its presence. In particular
a loan ending never destroys the owner.

The [source calculation](../src/steps/values/choices.rs) first
forms the ordinary words with their actual uses, as in 10–11.
At a test, fix the prefix through its operand and union the
remaining reads of each incoming carrier over **all** suffixes.
Only a named carrier can survive dispatch here. For `r` the set
is precisely the written argument occurrences `r` of later `show`
calls, with the common suffix included once. An inspection of
the new binding belongs before the test. Use the following cases.

* No future use on either leg. Keep the end at the last operation
  of the let.
* A future use on this word. The last `show` on it gives the end,
  after its inputs, at successful return. In [together](26/same_reader.rs)
  this is a single common occurrence. The call in an arm still
  takes its own copy.
* Demand at dispatch and no demand on this leg. End on its
  entrance, even if the leg is empty. Retain the departing name,
  its receipt and the set of uses that supplied the demand. There
  is no operation here to label as a last use.

This is exhaustive. In the second case no other split intervenes
between the test and the last use. In the third case demand in
the common suffix would contradict the hypothesis. Before the
test the answer can therefore never depend on a guess as to which
arm will run. A call borrowing `x` directly still ends according
to 25.

### The independent computation

Keep three objects distinct. Use all analysis instructions and
edges, including unwind and imaginary successors, for dataflow.
Use the ordinary walks of that body for the histories. Use
the corresponding walks after drop elaboration for actual
destructions. No new user choice occurs in the last step. Here
the selection in analysis MIR is just the two successors of a
boolean switch. A successful call has a distinct return effect.

[Recover](../src/steps/replay/loans/relations.rs) the location
inventory afresh, including starts, midpoints and every successor
with multiplicity. Compare the three variable relations against
the MIR visitor. Solve for a reference local `l`

```text
U(p) = Use(p) ∪ ((⋃ q successor of p. U(q)) ∖ Def(p)).
```

Storage changes are definitions. A drop of a String is no use
of `r`. No definition of a reference reads that same local here.
Starting at every use and propagating to predecessors until a
definition computes the least solution. The forward implication
follows by induction on propagation. For the converse use the
shortest path to the use with no intervening definition. In this
class cleanup adds no such use. A let inspection, a copy into a
temporary and the final saved argument are uses in their own
right. This proves the source disjunction at the switch from
the compiler recurrence.

On one ordinary word, between a single definition and its storage
end, `U` is an initial interval, possibly empty. From any later
member follow the word backwards to the definition. Every
intermediate location has a successor in the set. The interval
can end at a dispatch with no actual read there. Require exact
contiguity before representing it by endpoints. To explain an
entrance, follow the demanded successors from the dispatch to all
their actual reads and recover the named operand sites. Compare
these with the source's departing set. A silent entry cannot pay
for an end at a call or the converse.

## C · Why those demands account for a loan

The logical address of `r` is fixed by the sole `&x`. A move or
activation can make further use invalid even though the reference
binding remains full. A shared argument copies this address. Any
compiler reborrow obeys [11](11-calls.md). Each direct reservation
has [16's](16-exclusive.md) issuing and activating locations.
The only operations on the String through an exclusive reference
are inside a method with no reference result. No reassignment of
`r`, competing supplier, reference result, interior reference
field or choice inside a saved argument enters the proof.

Use the default NLL input relations, borrow set, region constraints
and `Borrows` transfer of the pin. From every carrier back to its
supplier require all positive edges. In the opposite direction
propagate issue indices through the complete graph of strongly
connected components. Require precisely the proved ancestors at
each carrier and none at a universal region. This checks negative
information even when a loan would be invisible on this leg.
For the single issue shared by `r` and all its copies, the only
local path to a use is through these carriers. The private loans
of 16 retain their own ancestry.

There are **two reasons** at a call accepting a reference.
The argument local is used at the terminator. Independently the
substitution of a late bound input is live there
(`rustc_borrowck/src/type_check/mod.rs`, the loop over
`late_bound_region` before `check_call_inputs`). Read the actual
[signature and call edges](../src/steps/replay/loans/calls.rs).
Each such input requires a distinct bound variable, matching
pointee and mutability, and a fresh terminal region reached by the
edge out of the corresponding saved operand at this terminator.
The terminal has no other predecessor, successor, local occurrence
or universal status. It cannot extend demand to another instruction.
Consequently both reasons contribute exactly the same ancestors
there. Require both before taking the union. The internal liveness
seed table is private to rustc. The second reason is reconstructed
from its generation rule and the checked instance. A comparison
of loan bits alone could not establish it.

Indeed, taking the union of carrier demands for each ancestor and
adding these terminal seeds gives its required points after issue.
The path from each such point back to the definition is forced by
the recurrence and the outlives path. Conversely, a further live
point would need some other local use, escaping region, destructor
demand or call constraint. The inventories above and the ordinary
signature and drop lemmas exclude each. An inferred region can
contain points before issue. This does not create a live loan.
Issue reach is a separate forward fact.

[Replay](../src/steps/replay/loans.rs) applies the actual early
and primary transfers to each prefix. Immediately after the early
kills require the complete set justified above. After the primary
effect require exactly that set extended by any reserve. A primary
write cannot kill a live loan here. A move conflicts with a live
loan, and the only other demand on `x` is the reservation which
activates at its own call. There is no transfer to a reference
destination on return. At each ordinary location independently
compare the union of prefix sets with both observations of the
whole-graph fixed point. The transfer generates and kills fixed
sets, hence distributes over this union. Check the union of
visited issues against the full borrow set. No cleanup creates
an extra one.

A difference between the previous primary set and the next early
set now identifies a transition. On each word every generated
issue must leave exactly once. The interval argument, including
the handoff to a saved operand without a gap, excludes reentry.
Account also for issue and end of every private loan before
projecting public ends. On the skip the precise transition is
out of the switch. Record its two locations even when both source
cuts are numerically equal. These checks recover the three cases
of A without consulting the proposed history.

## B · Why the whole edit gets this answer

Fix a physical break. Take the complete frontier of [21](21-if.md).
Above the test both suffixes contribute to demand. On a leg only
its own suffix contributes. Below the join both prefixes contribute
to possible losses. The same applies when the unit tail has to be
redirected for an insertion. No unit delivery is a carrier. At
the first break of an arm the selected edge has already been
taken. At the closing brace, a successful call that returns
directly to a shared join has already consumed its argument.
In that case a continued demand for `r` must come from the common
suffix. Following the edge into the join and killing loans early
there gives exactly that demand. Keep 21's **incoming** facts
for the ground slots. Otherwise another arm's move would affect
an edit inside this one.

Inside each such bracket no reference definition, applicable
inspection, reservation, activation, change of storage, public use
or change of selected successor intervenes. A final saved argument
is spent at its call. No insertion within either argument is
admitted in this class. Thus every contributing carrier is
present throughout the bracket or absent throughout. Check this
against its interval. The first conflict for `r`, if any,
precedes the bracket or follows it entirely.

For `x` let `F` mean full on every arrival, `L` a demand on
the existing shared loan, and `N` a later use of the present
value before replacement. A new issue itself is a use. No method
reservation spans an offered break in this class. Reading `x`
requires and suffices with `F`. A short exclusive borrow requires
also `¬L`. A move additionally requires `¬N`. Assignment of a
fresh owned String requires just `¬L`, since `x` is mutable
and a later read gets the new value. The earlier ground proof
applies to `c` and to any absence. Extending the original loan
through a move, assignment or activation conflicts at that very
operation. Conversely none of the allowed insertions satisfying
these tests creates a further use of `r`. A fresh short loan
expires within the new statement. A fresh owned value has no
references. The destructor of the old String cannot access `r`.

A read of `r`, including taking `&r` or copying `r`, demands
its sole supplier all the way back to `&x`. Search each prefix
since that issue for the **first** move or conflicting mutable
access. A reservation here conflicts on activation. With such a
witness the extra use is refused even when the reference remains
initialized. Without one, propagate the extra demand backwards.
It reaches the only definition on exactly the prefixes leading
to the insertion. The copy has no other destination with a later
use. The argument regions above are fresh leaves. There is no
other feed into a shared carrier to take demand into a sibling
past the fork. The only newly restricted prefixes are the ones
just tested. This proves sufficiency. The fixed installed reference
itself cannot be borrowed mutably or reassigned. In
[change](26/changed.rs) both names are full throughout. Only
one prefix has the conflicting activation. In
[first](26/two_reasons.rs) each prefix supplies its own reason.

The [source](../src/steps/values.rs) intersects permissions on
all visits. The [second reader](../src/steps/replay/control.rs)
unions the verified point facts and the independently derived
witnesses, including the conflicts. At each break compare the full
sets of holders by their issuing and receiving occurrences.
In particular, while a direct demand is open the occupant at
the break must be the issue’s own receipt on that visit.
Incoming event numbers need only agree up to the common prefix.
Retain each visit's own first conflict, even if another suffices
to refuse the edit. In particular a shared refusal with the right
four bits but no cause would fail comparison. Single supply is
essential here. The same argument cannot be applied to
[bridge](26/supply_limits.rs), even by checking each arm separately.

## D1 and E · Constructing the diagram

Start with the account of 25, with one column for every declared
name, one visit to each entry, exit and applicable operation,
all their locations and the complete slots at every offered break.
The additional obligations are the shared issue, each copy to a
call, the one end per visit, and the change at a first conflict
even on a column with no operation at that height.

At an end at a call, draw from the function sign to `x`. The
incoming copy still has its own track. At an entrance, draw
from `r` to `x`, with the arm token, issue, declaration and
departing uses. Give it its own track strictly between the fork
and the first break or action there. An explicit arm uses its
first body row. For the skip use the test's last row and the
`if` token. At equal event cuts order the control boundaries
by source byte. At the test's closing byte put the split before
the entrance. Even a zero-event arm has its own join after the
entrance. Order the operation and its returns before the next
event cut. The common end at the let or in the suffix has one
mark. A distinct end in each leg has two, each confined to its
own support. Their keys include both the issue and anchor.

A different permission can arise without an operation on `r`.
Insert a stop at the actual conflicting dot on `x`. For an
activation use the return dot charging that activation, including
the combined direct form of 25. The unusable stroke continues
until scope exit. Split every affected column, including one
whose only change in an arm is such a stop. If a later common
conflict is the first only on some arrivals, cut the shared stroke
once. On the others it is already unusable. No additional dot on
`r` is owed. These rules are applied to the union of the visits'
obligations before making the common prefix and suffix.

Why can these strips join? For `x`, a common final use of `r`
forces continued shared access on **both** incoming legs. Without
it every incoming borrow ends before reunion. Thus the incoming
strokes agree or one is missing because of a move. For `r`,
any missing permission gives missing at the join. No usable
stroke can disagree with another usable one here. Order the
incompatible operations on fresh tracks within their source
rows, also for two one-line arms. Allocate the outer and inner
sign clearances of 25. The dashed return from `r` requires only
its two column endpoints, on a track occupied by neither a sign
nor another transfer. The split and join shoulders use their own
space. This gives the construction even for [grouped](26/different_lines.rs).

For a borrowed slot at a break take the sorted distinct line
numbers of its ends over exactly the contributing words. One
number states the date, two state the alternatives. An end link
is owed for each distinct anchor, even on a common row. For
a lost reference retain the links to the issue and each distinct
first conflict. Group the dates by cause. Use “may” exactly
when a proper nonempty subset supplies a loss. With two different
causes and no usable arrival give their disjunction. Selection of
a leg never changes the summary below the join. The visible
return and the first conflict answer different questions.
One says when the program as written stops needing the loan.
The other says why a new use is refused.

## D2 and F · Reading it back

The contract starts from the compiler visits. For an entrance
recover the cut, the still-needed name and its actual reads on
other visits with this prefix. Resolve its arm token by the same
independent lexical check used for a leg. Require a distinct fact,
incidence and time for every end. Reconstruct the open set at
each break from **all** issues and those times. For an entrance
at the same event cut as a break, use the side of dispatch
containing the break. The [family](../src/steps/audit/marks/branch/family.rs)
must account for the full set of holders, dates and links or
the exact first losses, with the right certainty. The checker
reads the resulting sentences, including the modal verb, cause,
names and line numbers.

For each actual owner dot derive the height of the first loss
from the proved operation or activating call. Require the
corresponding stop even if the only visible evidence on the
other column is its change of stroke. Read every leg, junction,
unbranched interval and offered break as in 21. At a shared
stop on a later loss require that every arrival with no new loss
has already lost permission. A common stem gets the intersection
of these readings. The [track order](../src/steps/audit/tracks.rs)
requires the entrance strictly after dispatch and before any
subsequent effect. A returning arrow must have its dashes, the
right source and owner, the right two dots or sign and dot, and
the complete set of visits. The pressure of a narrow row cannot
authorize merging an entrance with a call.

Conversely read the printed arm order and follow one choice in
all columns. A common mark is visited once. An end on an entrance
is distinguished from a call by the absence of a function sign,
its actual anchor and its sentence. Distinct occurrences sharing
a row keep separate links. Factoring by these visible roles and
their supports recovers the original obligations. The private
call and storage bookkeeping stays behind the same interface
as in 11 and 16. This is a left inverse for the public diagram,
under 21's rendering and interaction premises. The [finite
checks](ends.rs) exercise it on the small grammar. They cannot
establish the general lowering and edit lemmas.
