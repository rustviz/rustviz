# 142 · Several hits of one arm

In [`pending`](142/outstanding.rs) the first arm of this
match has two entrances.

```rust
match c {
    Page::Title(_) | Page::Blank => (),
    Page::Index => (),
}
```

Both visits execute the **same blocks**, including the
entry and the continuation. Neither visit reads the text.
The compiler's later private choice, when there has been
a partial move elsewhere, still has to know which tag
selected the arm. In this example only one of the two
visits pays for a field of `c`. Selecting the first arm
must leave that payment possible.

## Rule

Retain [141](141-ranges.md), including its pin,
edition 2024, termination convention, bound on the width
of the drawing and bound on ordinary histories. Admit
`|` within a flat, unguarded test of one scalar or one
enum tag. At its leaves use the same patterns as before.
In particular an enum case can ignore fields. A reference
pattern, grouping or a name for the result of the whole
choice can surround it. Require that **the disjunction
itself introduces no names**. Thus
`n @ (1 | 3)` and `ref mut k @ ('a' | 'c' | 'e')`
qualify. The two installations in `n @ 1 | n @ 3` are
outside this rule. An ordinary pattern of a different
arm can introduce its usual names. Keep the earlier
condition on the shape of the decision, including at
least two useful arms or a refutable conditional `let`.

Flatten nested disjunctions in written order. Charge one
place in the test for each leaf, including ordinary
patterns in other arms and the implied failure of a
conditional `let`. When there is a disjunction the limit
is eight. Each leaf must still match a case missed by
**all** preceding leaves, including siblings. Use the
literal intervals and order of 141, distinct resolved
cases of the enum in a tag test and the complement for
a fallback. A useful range may overlap another. A leaf
can be a wildcard at the end of the very last arm.
There is no case analysis on the particular value of
the subject. Keep the former limits on types, including
the rules for inhabited alternatives, and on preparing,
binding, returning and destroying a value.

## A · One decision and three orders

Let `L` be the flattened list and `g` its map onto the
written arms. For now identify a leaf by its position.
The pinned builder expands the alternatives in priority
order. Its distribution into tests can work on `L`
even if the disjunction follows an ordinary pattern.
In `match_candidates` the test for expansion is
existential over the pending list. The cut in
`expand_and_match_or_candidates` is after the first
candidate with a leading disjunction **and another
remaining match pair**. That case is impossible here.
Expanding a level preserves the order and reduces the
number of remaining bars. Thus every level can be
expanded before choosing the next test.

* On a tag or literal table a candidate gives either one
  key and an immediate success, or the default. For a
  range use the test distribution of 141. One selected
  key or one successful range discharges the candidate.
  Failure continues with the same remaining candidates
  as if each leaf had headed a separate arm. There is
  no further field test, guard or installation en route
  to another test.
* When the builder rejoins the successful subcandidates
  it shares their entry before the installations. It
  has no different bindings to preserve. At these
  leaves there are no type ascriptions or never patterns
  either. The explicit type assertions of a `let` are
  outside this test. Thus the guard and extra data
  checks of `merge_trivial_subcandidates` succeed.
  This applies
  from the inside out, since a parent can add common
  bindings only outside the disjunction. Collapsing
  success targets therefore leaves exactly one target
  per written arm. The false edge starts at that entry,
  with the next arm's **first written** candidate as
  checking target. There is no corresponding edge from
  one successful sibling to another.

These are the specializations of expansion, matching
and merging in
`rustc_mir_build/src/builder/matches/{mod.rs,buckets.rs}`.
Induct on the pending segment as in 141. Between the
choice of a test and a success, distribution depends
only on keys and intervals. The map `g` is needed at
success, never in that induction. Test order can cut
across a written group. For [`alternatives`](142/signals.rs)
the arm `2..=5 | 6 | 7` has two entrances through the
table that contains `1` and a third through comparisons.
The imaginary edge from the first arm goes to the start
of `2..=5`. An empty jump into a shared entry is
bypassed in the analysis body. The checking terminator
at the entry is preserved.

For assigning numbers use written arms, then **keys
within an arm**, then the rejection order of 141. The
second order is canonical even on a tag table emitted
in declaration order. Compare `Bits` by unsigned bits,
then `Range` by its lower and upper optional bits and
inclusion flag, then `Variant` by declaration index,
finally `Rest`. Absent precedes present. Every key in
a group has a different rank by usefulness. In the
example the second arm has keys 6, 7 and the interval,
in that order. Its interval has global rank 3 starting
from zero. This rank is enough to name a bound in a
probe. The selected member is local to its arm. A
single switch with shared destinations takes the
probe `Table`.

Let `w(i)` be one for a direct table, otherwise the
number from 141 of ways past earlier failed comparisons
to leaf `i`. With `k(a)` completions of the selected
body, count

```text
sum over a of  k(a) * sum over i with g(i) = a of w(i).
```

There is one ordinary edge per hit, even for repeated
targets. The inverse takes the arm, the leaf's rank
inside that arm and the successive decisions to reject
at the first or second comparison. This is a bijection,
by the interval induction and the fact that the same
body can follow each hit of a group. Products for
sequential choices and the bounds of [20](20-paths.md)
follow immediately. The [source calculation](../src/steps/written/branches/ranges.rs)
stores each leaf once with the optional tests marked.
Check the resulting counts with saturation before
expanding the paths. In [`extra`](142/thresholds.rs)
three two-legged decisions require `4 × 4 × 5` words.

### What does a successful hit change?

The inspected storage and common input are unchanged.
One arm installs the same list of names, in the same
order, from the same places. In particular the outer
`@` always installs the whole value or a reference to
it. Erasing a disjunction from that installation walk is
justified by the absence of names inside it. Keep all
the events, transfers and scope boundaries of 141,
including any further read at installation.

Apply the [tag rule of 113](113-variants.md) **per hit**.
An explicit hit supplies that tag. A fallback excludes
every tag separately tested in the whole decision. At
a new inspection use its own answers even after a
different answer on this path. For [`rerun`](142/outstanding.rs)
all nine pairs of observations on the first outer leg
count. This last information can travel with an occupant
as in 113. It can affect an elaborated payment. It cannot
alter which names the source installed, or prove a
different answer for an edit of a common body. Continue
to join potential initialization at a destruction site
over all arrivals and to use the actual flags and
applicable private routes on each arrival.

## B and C · The common entry

Use both graphs of 141. On the checking graph a shared
success has the original checking edge and the original
continuation. No extra edge can transport a new
definition between the probes and an entry. Conversely
every continuation is reached on an ordinary path.
The projection of demands up to an entry to the subject,
and that of downstream demands to uses from all entries,
therefore hold by exactly the same cut argument. In
particular the holder of `*p` in
[`middle`](142/signals.rs) has a further use on both
arrivals at the second arm. On each entrance where that
use disappears, it supplies one later written witness.

A proposed use must pass at every copy of its source
gap. Before the shared entry none of the hit-specific
information is a new definition, issue, write or move.
After entry every suffix can follow any incoming hit.
The actual initialization and loan facts at that gap
still include **all** checking predecessors. Neither the
tag used to settle drops nor the particular ordinary
arrival is a premise allowing a use. There is no gap
inside a pattern. This proves preservation of the
old edit and last-demand lemmas, including the case
of different prefixes ending at one written arm.
Retain the instruction dates of every probe even when
the later runtime body omits its switch.

## D · Reading the instructions

For a [direct table](../src/steps/lowered/flow/cases.rs)
group actual outcomes by target. Convert discriminants to
variant indices with the compiler's table. Check every
predecessor with multiplicity. Exactly one entry lacks
the additional incoming imaginary edge. Following the
empty candidates from there must consume the others
once each, with their exact checking edges. The final
unreachable test for an exhaustive tag match is still
a separate obligation.

For a [comparison chain](../src/steps/lowered/flow/cases/ranges.rs)
first recover a start and an entry for each leaf as in
141. Group by entry and follow the starts indicated by
the imaginary edges. Several starts within the same
group can coincide. Require each start to determine a
unique group and the first written leaf to have this
start. Match the linked typed patterns bijectively with
the recovered keys of that entry, including the operand
and spans of the bounds. Count the actual incoming
arcs of every interior block, exhausted terminal and
entry. This gives the same partition as in A by the
builder's merge rule. It rules out a missing entry, a
foreign predecessor or a different arrangement hidden
by repeated targets.

Walk the actual arcs in order, including the real edge
of a checking candidate. For a comparison chain use the
last switch outcome as well as its target to identify
the successful leaf. Stable sorting by arm and member
preserves the failure order of 141. At [replay](../src/steps/replay/control.rs)
check every chosen value again. A key table hits the
selected key if present. A lower bound succeeds at a
hit or on passage to its own upper bound. An upper
bound succeeds just at a hit. Check a tag against the
discriminant of the selected declaration, including
nonconsecutive or negative discriminants. Following
the correct blocks without these outcomes could give
a wrong bill. The private reading in
[variants](../src/steps/replay/variants.rs) asks, for
each actual route, which arm **and member** would have
taken it. This is inverse to the explicit and fallback
evidence rule of A.

### A switch which disappears

The visit used for the borrow check and the visit used
to find retained drops need not have the same switches.
In [`suffix`](142/folds.rs) the two outcomes of the test
of `8` lead to the same entry. Removing that switch
makes the upper comparison of `2..5` have just one
continuation too.

At the pin `SimplifyCfg::PreOptimizations` can replace
a switch with a jump if all successors coincide and
collapse chains of empty jumps. In analysis MIR it
preserves the switch reads. In the interior of this
decision only an empty key test can disappear without
leaving a statement behind. A bound calculation leaves
its assignment. Trace the labels from
[runtime elaboration](../src/steps/replay/runtime.rs).
For a missing suffix start at its first missing switch.
Every intervening switch must also have disappeared,
every intervening block must have no statements and
every exit must be the **same** original entry. Check
these requirements on the entire original successor
graph of the omitted test. Induction backwards from
that entry proves that such omission preserves the
continuation and all flag and payment effects. In the
other direction, the first surviving comparison with
an assignment cannot be bypassed. Distinct entries
remain separated by their own installed operations or
arm bodies on this lowering. Even an empty unit arm
writes a unit to its destination. Check against the
original body, before any cleanup, that the tests to
bypass are interior and that their exits coincide. Thus the disappearing
interior tests form just such a suffix. Use the retained
prefix for the elaborated walk only. Each original hit
and original read is still required in the analysis
walk.

## E · Checking the debt

Count the leaves again from the typed patterns by
adding one per arm and the excess degree of every
disjunction. This works because in the admitted pattern
no two different components have independent
disjunctions. The [typed reading](../src/steps/audit/ranges.rs)
keeps written rows, checks for preceding coverage,
forms the test groups by finding the first conflict,
and counts smaller siblings to determine each rank.
From these rows it reconstructs the exact probe list,
member, weight and ordinal. Independently the check on
the [control cuts](../src/steps/audit/contract/basis/blocks/arms.rs)
expands each optional stage as two possibilities and
demands the whole ordered list at the indicated arm.
The previous instruction, use, witness and issue checks
then apply per word. At payments start with the raw
unfiltered private routes and the evidence of the
observed occupant as in 113. In particular a single
empty answer supplied by the wrong sibling fails even
when both histories agree on it. No incidence can be
inferred from the common body alone.

## F · Reading one leg

The leg links the whole pattern, including the bars and
all written names. The link must agree both with the
typed node and with a complete pattern between the
separators. In particular a leading bar within a
parenthesized group does not separate two alternatives.
The visible labels say `Arm 1.` and so on, with the
existing block and skip labels for a conditional. The
panel's exact sets are recovered by the expansion at A.
No particular order of comparison or success of an
alternative is promised to the student.

Pinning a complete list of written choices still gives
exactly its class of words, by the first-differing-leg
argument of 141. Public occurrences and uses are common
within a class by A through C. There is **one change to
the last paragraph of F in 141**. It is no longer true
that the support of a payment is always a union of
these classes. For a contact with word set `H` write
`P` for the words having at least one paying private
answer and `M` for the subset also having an empty
answer. For a nonempty selection `S` at this contact,

* payment is possible iff `S` meets `P`,
* payment is certain iff `S` is contained in `P` minus `M`.

Indeed a private answer on a word in `S` is exactly
one possible completion of the selected observation.
Existential and universal quantification over that
finite union give the two tests. These are precisely
the conditional triangle and ring of 113. Apply the
ordinary leg and contact incidence tests before these
two tests, including on a preview. Keep all the ordered
lists of charges and the empty possibility in the
unrestricted words and print as in 113.

For `pending`, in arrival order starting at zero, the
first match arm selects `{2,3}`, the payment set is
`{2}` and the mixed set is empty. Even after selecting
the complete list, the triangle is visible and there
is no ring. In `shared` the first arrival also pays
for the second field of `Both`. Reading back the leg,
labels, qualified lists and triangle now gives exactly
the public observation including this remaining
uncertainty. Assigning each private answer to a
particular comparison or bar is outside the public
vocabulary.
