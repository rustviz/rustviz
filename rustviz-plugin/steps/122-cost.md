# How much work can a call add?

In [tea and coffee](122/tea_and_coffee.rs), `main` has 60 lines,
eight visits, five calls to `longest` and eight named columns.
The compiler uses 520 locals besides the return slot and 1,671
instruction locations. Counting a column for each temporary
charged 6,951,360 cells. Taking every reference with every loan
charged another 332,061,120. Either charge alone stopped the
drawing in step 121.

Of the **24,840 possible pairs, 186 occur** in the compiler
transfer relation. A count before replay gives an upper bound
of 222. This page now fits.

This replaces the size rules for the [grid](1-membership.md),
[mutable links](19-pointers.md), [extra definitions](67-carriers.md)
and [results with several inputs](75-choices.md). Keep the original
`witnesses` field in the checked export for comparison. It no longer
decides membership.

## Count a pair only where the loan can reach

Take the compiler body, including private operations, cleanup,
both installations at a replacing drop and the other arms.
[Build a graph](../src/steps/lowered/traffic.rs) on locals. A copy
or move of a reference adds an edge to the destination. An indirect
borrow adds its base. A call returning a reference adds **every**
reference operand local to the result. A literal supplies no loan.
Ignore time, kills, branch selection and which input the signature
requires.

For each loan, start at the local receiving it. Count that local and
every other reachable local once for the loan. Call the sum P.
The [actual transfer relation](../src/steps/replay/loans/relations.rs)
starts at those same destinations. Each of its steps occurs above,
including the input to a private reborrow. Induction on a transfer
path gives inclusion. Cycles and opposite orders of copies across a
fork are harmless because the search marks a local on its first visit
from each origin. [Replay](../src/steps/replay/loans.rs) also
requires the actual count to fit.

At each origin also count the following possible extra links.

* A declaration of a local mutable reference.
* A plain mutable reborrow from one private local into another.
* Each definition of a reference after its first definition, counting
  a parameter at entry. This includes alternatives without a loan.

Propagate these counts in the same direction and call the sum A.
For a given destination, a predecessor search can encounter only
sources reaching that destination. With one definition per local a
copy chain has at most one initial source. An additional definition
can supply another. A call combining several inputs can introduce
more predecessors at once. Every additional **loan** reaching it is
already in P. Mutable links have their own terms above. These counts
allow the solver to visit all relevant locals, even when only one
binding is visible.

[The listing check](../src/steps/audit/listing/cost.rs) works in
reverse. For each possible holder it visits its predecessors, counting
issuing assignments at the visited locals. It counts writes by
destination and subtracts the first definition except for parameters.
Thus the two computations count the same reachable pairs in opposite
orders. Neither uses the result of the other to decide membership.

## What is shared by the visits?

One print can contribute constraints at **every** compiler point.
On a 60-line example with string conversions and three forks,
1,127,499 outlives triples were being indexed eight times. Formatting
also rebuilt a point index for each visit.

[Build the incidence lists](../src/steps/replay/loans/calls.rs) once
per compiler body. For a pair of regions store either its exact
points or one entry covering all points. Only equality of the sorted
distinct points with the whole range justifies that entry. The
[duplicate test](../src/steps/replay/loans/calls.rs) removes a point
and leaves a duplicate elsewhere. Check both directions. Keep the
original multiplicities where a terminal edge must be unique.
Versions of a call's private regions, liveness and evidence still
belong to each visit.

[A formatting path](../src/steps/replay/loans/format.rs) may take
an edge only at the assigning instruction. Searching the body graph
with that filter gives the neighbors of the old single-point graph
in the same order. [The independent check](../src/steps/audit/witnesses/dates.rs)
collects exactly the triples owed by installations and parameter
paths. It removes them only on seeing the raw compiler input for
those points. No compressed edge can vouch for itself.

## Bounds on a function

Let W be the number of walks, R the number of source rows plus
additional insertion positions on the same row, I the number of
locations, H the larger of I and R, and U the most mentions of any
one local in MIR. Include statement and terminator locations. Use
saturating arithmetic. [Check](../src/steps/lowered.rs) the following
in order, accepting equality. Repeat with the additional positions
when the written body is available. If the scratch count already
exceeds the limit with one walk and no extra positions, both readers
can skip reachability. A prior test will refuse the function.

| First failed comparison | Count | Maximum |
| --- | --- | ---: |
| grid | max(1, named bindings) × H × W | 1,200,000 |
| scratch | locals other than the return slot × H × W | 24,000,000 |
| uses | U × max(I, U) | 1,200,000 |
| paths | (control-flow edges × move paths + outlives triples) × W | 400,000,000 |
| constraints | raw outlives triples in the body | 4,800,000 |
| loans | loan count × strongly connected region components | 1,200,000 |
| ancestry | A × R | 1,200,000 |
| replay | max(uses, loans, ancestry) × W | 4,800,000 |
| pairs | max(P, A) × H × W | 96,000,000 |

The statement explanations expand at insertion positions. The
instruction scan can visit private carriers between statements.
A maximum with a ceiling applies the same ceiling separately to
each term. The 64-walk limit, the width of a fork, and the other
source and layout limits stay in force. A refusal reports the
measured count and its bound. Other functions on the page retain
their own decisions.

## Choosing the ceilings

Observations below are single release drawings on the build machine,
including the compiler, checks and page export. During calibration
the size limits were relaxed to observe the work on both sides of
each boundary. Wall time and peak resident memory vary by machine.

| Caller | Before indexing once | After |
| --- | ---: | ---: |
| 60 rows, three forks, five calls over String | 3.70 s, 244 MiB | 0.36 s, 132 MiB |
| With str conversions | 3.66 s, 247 MiB | 0.38 s, 132 MiB |
| Three values in each print | 9.54 s, 451 MiB | 0.78 s, 169 MiB |

* In a denser 60-row version with single-line forks, 21.43 million
  scratch cells, 4.46 million triples and 3.72 million loan cells
  over the walks took 1.30 s and 196 MiB. At 68 rows the counts were
  28.60, 6.00 and 5.01 million, taking 1.68 s and 232 MiB. At 78
  rows the page took 2.22 s and 270 MiB. The scratch, constraint
  and replay ceilings leave room above the first example.
* Repeatedly assigning the result to one name reaches 86.22 million
  possible pair visits in 60 rows. This took 0.88 s and 144 MiB.
  A chain of 72 calls on distinct bindings took 1.62 s and 208 MiB.
  At 84 calls the grid and pair counts were 1.26 and 109.82 million.
  The drawing took 2.24 s and 240 MiB with almost 8 MiB of output.
  The pair limit falls between these workloads.
* Retain the existing per-walk ceilings for large individual sets.
  The [opposite copies](branches.rs) still hit the ancestry bound.
  A [chain of 24 private links](pointers.rs) has 300 reachable
  pairs of link and destination. Its limit now falls at 4,000 rows.

These are conservative limits on work. They do not guarantee a
runtime or imply that every refused function is expensive. A
reachable pair can be live for only a small part of a walk. On
the first 60-row example 129 of 23,852 pairs were reachable, and
the main scan visited live pairs 70,616 times across the eight ways.
