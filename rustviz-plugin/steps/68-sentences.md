# What must still be borrowed?

In [all](68/reserving.rs) consider `a.push(p.len() + q.len())`.
The call reserves a mutable borrow of `a`. During evaluation
of its argument Rust still needs `a` for `p`. It may also
need `a` for `q`. Saying “Rust may still need a for p or q”
would lose the certainty about `p`.

The five calls give the same set of names on taking the union.
Here are the incidences at their reservations. Number visits
in written arm order from one.

| Call | Needs `a` for `p` | Needs `a` for `q` | Distinct earlier issues per visit |
| --- | --- | --- | --- |
| `all` | 1, 2 | 1 | 2, 1 |
| `cooccurring` | 1 | 1 | 1, 0 |
| `exclusive` | 1 | 2 | 1, 1 |
| `crosses` | 1, 2 | 1, 3 | 2, 1, 1, 0 |
| `cardinality` | 1, 2 | 1, 2 | 1, 2 |

## D2 and E

Use the language and premises of [the page](68-picture.md).
A through D1 stand as before. Extend the
[conjunction rule](68-words.md) to the explanation on the
**reservation itself**. This is a different position from
a break inside the arguments. The latter may have further
receipts and even new loans or different readers.

At each reservation take the preceding immutable demands of
the reserved place from the local histories. The two-phase
argument in [16](16-exclusive.md) and the checks on
[activation](../src/steps/replay/loans/activation.rs)
establish the prior issues and their absence at activation.
The carrier argument in [68](68-receipts.md) gives the
demands including requirements by lifetime alone. In
particular `q` can impose a lifetime even when its present
address is different.

For each declaration `s` let `C_s` be the set of visits
having such a demand for `s`. Use “still needs” on the
whole crossing and “may still need” on proper nonempty
subsets. Conjoin exactly equal sets. Give certain names
first and the remaining groups by their first declarations.
An expression such as “may also need” joins a certain
statement to one possible statement. It does not assert
the coincidence of two different possibilities.
The [construction](../src/steps/page/branch/table/consequences.rs)
keeps the list of demands on each contributing visit.
Thus incidence is existential in issues, independently
for each name. In particular a copy never removes a name.

Count distinct issues within a visit. Give the exact count
in the ordinary explanation when the holders are all
certain and the count is invariant. In that case use “borrow”
of the holders only if every demand is for a reference with
that actual address. The weaker “needs … for” also covers
the lifetime case. When the count varies even though all
holders are certain, “each immutable borrow ends” is justified
by the universal activation condition. A single issue held
twice is still one issue. When the holders vary, “any such
borrow ends” asserts the same fact for each contributing
issue without asserting how many there are.

At a break order alternative addresses by declaration, with
an anonymous literal last. Do this also for the alternative
owners of an address surviving a pointer's departure. There
the one generic description of incoming values can cover
several incoming parameters. Keep every actual witness.
The order of arms can still determine which visit pays an
arrow.

In [points](68/same_line.rs), line 8, the printing call
borrows **both** counters immutably. It spoils the old
receipt of `score` by one of those actions on each visit.
Use one plural subject and one date for adjacent certain
actions with the very same verb and single date, with
declaration order breaking date ties. Keep named activations
separate since two calls bearing the same name could be
different invocations on the same line. Certainty here is
about the occurrence of each action, as in
[67](67-carriers.md). Joining the subjects is valid since
every visit includes each predicate and there is no claim
that they each cost that receipt its use on every visit.
Compare `separate`. Both actions have date 24 but neither
is certain. No conjunction follows from the common date.

## F

The independent reader checks each contract's holders
against its receipts and collects the [lists of visits
by declaration](../src/steps/audit/marks/branch/family/payments.rs).
Equality of lists is equality of supports since the lists
use the common enumeration and a name occurs at most once
per visit after collecting its receipts. The number of
loans in each contract is the cardinality of the set of
issues. Read the quantifiers and subjects in the visible
text. Check the sites on both endpoints, including the
local uses, ends and supplying writes for a shared arrow.
The [language of conflicts](../src/steps/audit/speech/across.rs)
checks the number of each verb and the date after its last
subject. Each subject still needs its conflict witnesses in
the [inverse of 68](68-receipts.md). Repeated indices in
the links remain significant.

Thus a loss of a certain holder, a spurious alternative,
a wrong date or a missing link fails publication. English
alone does not identify the visit sets of different
possibilities. In particular the two clauses of `exclusive`
and `crosses` have the same wording. The visits and checked
links distinguish the two cases. See the [attempted
alterations](../src/steps/audit/tests/paths.rs), the
[public panel checks](page/receipts.rs) and the
[installed examples](../../rustviz-lib/tests/delivery.rs).

## Does one visit need its own sentence?

At L8 of [through](18/store_tracks.rs) the call has already
supplied a value. Its delivery through `p` replaces the old
value of `book`. The [order of 37](37-order.md) follows from
the destruction and installation at that destination.
Neither their order nor the supplier depends on the number
of visits. A local event number and a position in the table
are two ways of identifying the evidence. The writer receives
only the claim. The reader checks the evidence identity,
then reads the same grammar in either case. For this store
the required caption is “The old value of
book is dropped. Then the result of title moves into book
through p.” Leaving `book` out, reversing the clauses on
both endpoints, or assigning the destruction to `p` fails
the [caption check](../src/steps/audit/captions.rs).
