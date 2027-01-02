# 141 · A single arm can have several entrances

In [`later`](141/intervals.rs) there is a read of `*p` in
the subject of the match. When can we change `i`?

```rust
let p = &i;
match *p {
    1..4 => i = 0,
    -2..1 => see(p),
    _ => i = 10,
}
```

The last arm has four ordinary entrances. Rust can reject
the first range at the lower or the upper comparison and the
second at the lower or the upper comparison. In particular it
admits passing the first lower bound and failing the second
lower bound, even though `1` exceeds `-2`.
Its paths have no test for consistency of the answers. All
four entrances leave `i` free for the assignment. On the
first arm the assignment is also good. Removing the demand
of `see` at that entrance can require going one instruction
*further* than the last comparison.

## Rule

Use [140](140-drop.md), with the same pin
`nightly-2026-05-01`, Rust 2024, the same loan and
ordinary-completion conventions and the same bounds. Add
to a flat integer or character test a range with one or
two literal bounds. Use Rust's integral literals including
bytes, the appropriate negated literals, and character
literals. Keep the resolved type, including target width
and Rust's own treatment of the written bits. Admit the
existing binding, `@` and reference patterns around this
test. Keep the former rules for computing the subject,
projecting it, the positions of choices, an unguarded
useful arm with a body, and a refutable conditional `let`.
In particular one can examine a call result, test through
a pointer, make a new reference in an arm or select a value
for a later argument. The admissible surrounding computation
is unchanged. The inspection itself can require only tests
of this **one** place. No named constant endpoints,
alternatives within a pattern, guarded attempts, tests
within product or variant fields, chains or loops here.

Use the ordinary type order for usefulness. A pattern must
cover at least one value that all preceding alternatives miss.
A conditional `let` has an implicit final fallback. Check
coverage also at the last pattern. In particular the
[fourth arm of `inside`](141/indexed.rs) adds nothing.
A character has no surrogate values. The two character
ranges of [`closed`](141/indexed.rs) suffice.

Representation matters even when two denotations agree.
For the pinned lowering a finite closed interval with
equal ends is a key. An interval such as `4..5` has
two comparisons. An absent lower or upper end contributes
no comparison at that end. Use the compiler's primitive
orders throughout. In the
[written account](../src/steps/written/branches/ranges.rs)
flip the sign bit for signed types, normalize open right
ends by predecessor, and subtract each closed interval
from the uncovered pieces. Endpoints fit in `u128` even
at the two extreme types. Form a predecessor or successor
of a cut only on the side containing a remaining value.
The induction invariant is the exact complement of the
preceding patterns in the inhabited domain. This is a
decision about the patterns. The value of the subject,
even a literal, never reduces the alternatives.

## A · Control and the account of an arm

There are three orders to preserve.

* Written order determines which pattern takes priority
  and the order of the legs.
* The order of tests determines the instructions preceding
  the selected continuation.
* An order on arrivals gives each complete ordinary path
  one number, even when the final test, body and every
  visible action coincide.

Write a residual problem as a list of candidates followed
by one failure continuation. Each candidate has a test
and an immediately successful remainder, namely its
installations followed by its body. A wildcard or final
unrestricted binding acts as the last continuation.
With full explicit coverage the final continuation is an
unreachable check. The following recursion gives the
order of the tests.

1. For a leading range collect the longest following
   prefix disjoint from it. Test its lower bound if
   present, then its upper bound if present. Each failure
   goes to the problem on the collected prefix with the
   unexamined suffix for continuation. Success enters
   the leading candidate.
2. For a leading key grow a table of keys with a list
   of ranges waiting for the fallback. Stop *before*
   the first key in a waiting range or range containing
   a key in the table. Each hit enters its candidate.
   The remaining outcome goes to the waiting list with
   the unexamined suffix for continuation.

Within an interval comparison use the numerical order
including the gap in `char`. Exclude that gap only from the
usefulness and exhaustiveness questions. These are the
corresponding cases in
`rustc_mir_build/src/builder/matches/{mod.rs,buckets.rs,test.rs}`
at the pin. To see the specialization, every success
already discharges the sole test required by that pattern.
Equal earlier tests would violate usefulness. Each other
member of the distributed prefix can only be tried on
failure, in its former order, and the first undistributed
candidate starts the same suffix on every failure. In the
table case adding a key requires checking **all** waiting
ranges. The converse is necessary when adding a range.
These are precisely the conditions for assigning each
candidate irrevocably to one outcome at this stage. A
conflict also terminates the pending segment, so a
subsequent table cannot collect keys past that boundary.
For example the `-1` in [`boundary`](141/indexed.rs)
has a switch to itself although `13` is also disjoint from
`0..=10`. Induction on the decreasing list proves the
recursion and preservation of source priority. No copy of
an unexamined suffix is needed.

Write O for ordinary successors and G for the full
checking graph as in [22](22-match.md). On O expand a
test with two bounds to two binary decisions with a common
failure continuation. Suppress the final impossible suffix.
A key group contributes one probe on each path through its
table. Each actual bound comparison contributes one probe.
Every trial has the tested place, the ordered probes with
their operand indices, and the selected written arm.
The comparison result is recoverable from these alone.
A key hits exactly if the selected arm belongs to its group.
A lower comparison passes when its arm wins or its own
upper comparison follows. An upper comparison passes just
when its arm wins.

For a fixed arm its incoming list has one independent
binary choice per preceding *failed two-bound test*. To
prove this, start with one empty list. Successful tests
and failed key groups have a unique trace on each
incoming list. At a failed range append either the sole
comparison or, for a bounded range, first the lower alone
and then, on a second copy, both. Thus, with `j`
preceding failed pairs, the count is `2^j` and the
lexicographic order has earlier failure first. Number the
incoming lists by written arm and then in this order. This
is a bijection with the ordinary trials. Store the longest
list with the optional comparisons marked until the
function's cost has been determined. This also gives the
inductive step for the i-th ordinary choice in a word.
The body can repeat the construction. Multiply by its
own number of completions on each arrival and sum over
arms. Multiply counts for successive decisions. The word
property of [20](20-paths.md) now applies to trial
ordinals. Its partition is checked before taking any
projection.

There is one written evaluation of the subject. In
particular a call producing it can do work and can
determine a fresh lifetime. Through the probes the place,
contents, effective address and all receipts remain
fixed. A primitive comparison can read that same place
again. It cannot call code, create an issue, write to
public storage, move the tested object, bind a name or
change an address. Carry one source inspection with this
ordered list of reads. Reuse the transitions for installing
a pattern and delivering and closing an arm. At entry no
name from another arm can be present. A binding can demand
another read here, even after a successful probe of the very
same place. Thus the previous induction on events, frame
entries, deliveries and payments for destruction holds
separately on every expanded visit.


## B and C · The last use and its witness

For G keep also the edge from an empty successful candidate
to the start of the next candidate in **written** order.
The latter can be a test, even when that test has an
ordinary predecessor from a very different place in the
list. Include the mention and, on exhaustion, the
matched-place check. On this subgraph there are two useful
projections. They have different domains.

1. Before the decision, every demand by the probes for
   a particular pointer is a demand by its first read.
   The mention and any matched-place check have the same
   projection. The pointer has that same definition
   throughout the tests. For an earlier choice which
   requires a witness, the different paths through this
   subject supply one and the same written use.
2. Asking whether **some arm** needs the incoming definition
   starts at the continuations after these probes and any
   empty candidate. Use all these entries and from them
   the original G, stopping at a new definition as before.
   A fallback comparison, by itself, supplies no such arm.

To justify the second projection cut G at the first
instruction of each continuation. The set of possible
crossings is exactly the set of ordinary entries. Inclusion
from right to left follows by usefulness and the trial
construction. Conversely every empty edge goes to a member
of the same finite decision. Even after several such edges,
a crossing must be at one of those entries. An exhausted
path need never cross. Up to any crossing only private
booleans have changed, and even through a test repeated on
a checking path there is no new definition, issue or
transfer of a reference. A use up to the next definition in
one of the continuations therefore supplies the same
incoming demand on the ordinary path to that continuation.
An extra path ending earlier at a test can only add a
demand accounted for by the first projection. This argument
depends on the absence of guards and further tests on
different places.

For a proposed use at a gap, take all its copies. There
are no such gaps between the comparisons. The old test
for a distinguishing choice in the additional uses of
[the contract](../src/steps/audit/contract/basis/edits.rs)
compares trials. Two words can first differ within the
decision and agree at every written arm. Before this
decision the copies with these prefixes are both required.
After it the selected arm has the same incoming definitions
and all the same suffixes on either prefix, by the product
in A. In particular a future demand on a different suffix
has a representative with the current trial. Discarding
a peer separated before the gap therefore loses no future
demand. This proves preservation in both directions of
the earlier conflict and transfer test for a single edit.

Use actual instruction dates for determining which loans
end. The projections do **not** give dates in the checking
graph. A loan can cease to be required just after the first
read, at a later comparison, at a switch or at the real edge
of an empty candidate. A loan lost here whose holder has
a demand in a different continuation ends on entry, with
the corresponding later witness. With only inspection
demand its last written use is the operand of the decision.
In [`both`](141/intervals.rs) this is `*p` even on
a path checking the upper bound. The source date denotes
the whole inspection. Nothing can be inserted between the
two copies of `*p`. Order inspection ends before entrance
ends for display within just this interval. Keep each
original edge even if it puts two loans in the opposite
order. The older observation at each statement gap now
follows unchanged. In particular the ability to borrow in a
body follows from the actual state at its entry, never from
the apparent outcome of a comparison.

## D · A second derivation

Recover a decision from [the raw
blocks](../src/steps/lowered/flow/cases/ranges.rs).
Start at the place mention. A node is either a switch on
a copy or the comparison and boolean switch. Check the
precise operand order, type and bits, and one private
definition and one consumption of each result. A second
comparison on success of the first must check the upper
end at the same source extent with the very same failure
target. An untried remainder can only follow the failure
of a group. Require all interior blocks to be exactly
such tests. Exhaustion requires the check on this mention
and an unreachable terminator. Otherwise the last fallback
is an ordinary continuation.

This recovers groups in test order. For written order,
record a start per candidate. The first key in a table
starts at the switch and the others at their entries. A
pair starts at its lower comparison. Follow the imaginary
links, consuming the starts once each. Require empty
candidates and the exact multiset of predecessors of the
recovered nodes below the root. Compare case spans,
selectors, operand, and the bounds' own spans to the
resolved occurrences. These conditions exclude both an
unaccounted entry and an alias between two candidates.
A second visit to a shared suffix must still cross its
outgoing edges. Compute costs by reverse summation over
edges first. Then walk all actual successor lists, with
zero before the other outcome of a comparison, and stably
sort by recovered candidate. Induction from the end of
the chain gives exactly A's numbered list. The reader
does not consult A's partition into disjoint prefixes.

At the root replay the first read as an ordinary operand.
The comparison and consumption of its flag together
supply this read in the comparison case. For each visit
cross all the certified interior instructions. Check the
selected original targets in order. Keep dates beginning
just beyond the first switch and ending at the real
entry. From this point the correspondence with the
ordinary body is the old one. In particular both a
refutable `let` and a `match` can have a binding after
the tests, with its own read, date and destination.

For the [check on the
dates](../src/steps/audit/witnesses/probes.rs), recover
the instruction of every read on that path. Demand
adjacency, place identity, the empty edge when due, and
complete payment for all switches. For indirect reads
identify the holder's local and require exactly the uses
in rustc's facts over this interval. For each reported
interior loss reapply rustc's early effects on that very
issue up to the first loss or the certified end. This
singleton test is valid because an early removal acts
memberwise and nothing in between issues a loan or kills
one by a write. Require both ends of the precise edge.
The path and the holder's later uses are checked separately.
Allowing an arbitrary edge projecting to the same dot would
lose this part of the correspondence.

## E · What is owed

The [independent count](../src/steps/audit/ranges.rs)
decodes the resolved literals using the compiler's extrema
and a width mask. It orders the preceding intervals and
tests coverage from left to right, counting the character
gap as already covered. For the next test group it looks
for the first conflicting pair in the segment. This gives
the cut of A because every earlier pair permits the new
candidate and this pair requires two outcomes. Recursing
on those still waiting and then on the rest gives a
matrix of probes and multiplicities per written arm.
Use these weights also when recounting the paths of
the whole function. On each visit require exactly the
selector, mandatory tests and ordered optional tests
of its rank. Read the pattern including its bounds at
its source links. The resulting obligations on events,
loans, payments and text follow the existing per-word
checks.

There are still at most eight written legs and 64 ordinary
words. Charge the written width before expanding the
matrix. Add weights with saturation and propagate them
before duplicating the common suffix. For instance
[`chain`](141/indexed.rs) owes `1+2+4+8+16+32+64`
visits. It gets a notice. Every admitted word still
participates in checking each universal claim. In
particular multiplicity is never evidence that something
happens on every entrance.

## F · Reading the page

One leg stands for one written arm. Link it to the whole
pattern and label it by its number or the corresponding block
or skip. Recover the subject, every written arm and the
fallback of a conditional `let` at those links.

For F quotient the paths by their list of written choices.
By A all successful inspections of one arm have the same
public operations and definitions. By C there is no change of
permission, public loss or editable gap between its possible
reads of the subject. Thus no operation of the public flow
distinguishes the two rejections of `1..=5` on the way to
`_`. A triangle on that leg answers the question about the
String left on precisely that arm. The proof just below
shows that the same observation holds even in the presence
of other choices, pins and print.

The exact numbered paths still matter for certification.
The linked patterns, resolved types and pinned decision rule
of A determine every group and comparison. Expand a group
by that rule, doubling the entrances at each earlier failed
pair, and recurse into the selected body. In this example the
ordinary supports are `{0}` and `{1,2}`. Require these actual
sets in the panel, even for one triangle paying twice.
The [independent count](../src/steps/audit/ranges.rs)
and the check of the leg supports implement that reading.
No additional order information is needed in the tooltip.
In particular an instruction order chosen by this compiler
would give no further answer about using a variable.

### Pinning every choice

The operation of a button in [39](39-paper.md) is
intersection with its leg's support. With just key tests
a complete selection singles out a word. For the extended
decision it gives the entire class of words with this list
of written choices. Indeed any word differing in its first
written choice disagrees on that leg. Otherwise it reaches
the same body and the same subsequent written decision.
Induct over this body and the remaining continuation.
Equality of the complete lists therefore characterizes
the intersection, in either order of clicking.

Every support used for light or dark ink, for a possible
drop and for the certainty ring is a union of such classes.
Within one class only the private probes can differ. By A
the same written operations see the same definitions and
the same initialized parts. By C the endpoints of any
loss inside the decision project to the same use or
entrance, since the demands at the continuations, the
tested place and the chosen arm are unchanged. With
identical public incidences and completions, grouping by
source and column includes all these trials or none,
including in the accounting for conditional payments.
This proves the previous screen and print rule with the
class selected. One need never click a comparison result
to recover a missing occurrence.
