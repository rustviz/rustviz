# One more statement at a join

Above line 29 of [copies](36/which_write.rs) neither `old` nor
`copy` can be used again. Both hold the address of `n`. Both
would require the original borrow across the possible assignment
on line 27. But `old = &1;` works there. The same edit naming
`copy` fails. The arrow that copied the address says nothing about
this difference.

## Rule

Keep [50](50-expressions.md). Take the [answer vocabulary of
19](19-answers.md#b-and-f--what-the-sentences-assert), including
its distinction between an invitation to assign and silence.
This step changes no membership decision. Use the same compiler
and normal successors as [36](36-with-19.md) in edition 2024.
An answer concerns **one** new statement, with a value of the
right type and sufficient lifetime.

## A and C · How long does the object remain borrowed?

Fix a visit. Order operations and entrances as in
[43](43-contract.md). An entrance at cut `k` precedes operation
`k`. Two entrances at that cut are ordered by the ends of the
tests. Retain this order until resolving a visible date. A row
alone would identify neither an operation nor an entrance.

Let `U(i)` be the greatest demand for issue `i`, over its
keepers. A keeper can be a named receipt or a saved operand.
Include the demands at entrances given by the extension lemma
of 43. The last restriction on access through an intermediate
pointer can be earlier than `U(i)`. For example, at line 8 of
[across](19/last_use.rs) the slot of `r` ceases to exist.
The last demand for the object is the write on line 9. Keep
**both** events at a storage death. No choice here can separate
such a death from a later entrance. A retirement needs a local
mutable reference. The choice rule excludes one.

Independently assign each keeper `h` a date `D(h)`. A waiting
operand gets its call completion. A name gets its last direct
use including any inspection, or at least its installation.
Also give it any later entrance at which the same prefix has a
continuation needing this receipt. Finally, propagate dates from
deliveries back to their suppliers, taking maxima. The
[backwards calculation](../src/steps/audit/contract/basis/chains.rs)
uses the operations, receipts and reachable uses. It consults
neither an end nor the parents of a loan.

**Lemma.** At a break where `i` restricts its place,

```text
U(i) = max { D(h) | h keeps i at this break }.
```

The argument of 19 for a use on this visit applies up to the
entrance where the visits separate. A demand on another
continuation is represented by an incoming receipt up to that
entrance. Trace that receipt backwards through deliveries to
the break. A copy before the entrance continues to require
every issue of the supplier. The supplier can cease earlier
if that copy is already present at the break. In that case
use the copy. There is no unnamed reference argument in flight
across a choice. Thus every demand contributing to the left
is attained on the right. Conversely a later date reached
through such a delivery or entrance witnesses a need for every
issue carried by that keeper. This proves the reverse inequality.
A gap with no surviving restriction on the place makes no
assertion about its keeper.

## B · What can be said in common?

Let `A(g,s)` consist of all visits to the written break `g`
with active slot `s`. This family is nonempty for an offered
line. A visit outside the block contributes no answer. On
each visit retain the occupant, first conflict if any, lookup
winner and keepers. Intersect every edit permission over
`A(g,s)` as in 43. These two operations do different work.
For instance above line 9 in [maybe](29/may_have_one.rs)
two visits have a String in `s` and two have none. Reading
fails. Assignment works on all four. With the fixed `s`
in [refill](21/refill.rs) assignment after just one first
write fails, even on the legs that could accept it alone.

The [line vocabulary](../src/steps/words.rs) carries [permissions
of an answer](../src/steps/answer.rs). It has no binding
mutability flag to license an edit. Assignment has three
outcomes in the words. A refusal requires a negative answer.
An affirmative answer for an incoming `&mut T` leaves the
offer unspoken for the lifetime reason in 19. All other
affirmative answers authorize the offer. Use it at an unusable
reference or a moved or possibly absent value and in 19's
description of a restriction through a pointer. A definite
empty declaration still says only that it has no value yet.
Where a spelling selects another binding, no assignment to
the hidden one is offered.

The following are the additional conclusions. Dates are sets
of source rows. The order of the referents in two arms is
their written order.

| Words | Necessary and sufficient evidence in the alternatives |
|---|---|
| May have no value yet | Some visits empty and some occupied, none moved |
| Moved or may have moved | At least one move of the last occupant. Include just those dates. State the possibility of an empty slot exactly when it occurs. A remaining full slot makes a move uncertain too |
| One reference to either of two owners | Two full receipts with direct issues from these distinct owners and the same holder. Equal owners give the ordinary singular sentence |
| May be borrowed immutably | One visit has that single shared loan kept by the named holder, with this last use. The other has the free value or the stated move. Assignment fails in both combinations after intersection. A read works only in the former combination |
| Cannot use the reference after a possible change | All visits have this holder and local referent. Give exactly the kinds and dates of the first obstructions. Use the possibility form just when some visit is unobstructed |
| An ordinary borrow with several end dates | Same subject, restrictions, number class and holders on every visit. Give all last demand rows |

For the last two rows the set of dates for one phrase can be
large. One or two dates are explicit. With more, “on L… or
earlier” gives the greatest, and the links still include the
witnesses. A direct borrow and an activation needing no call
qualification have the same printed verb. They remain distinct
obstacles until this grouping. A qualified activation keeps
its own call and date, even beside a different verb.

There is no case here for a reference initialized on only
some arrivals. A local shared reference outside the rule of
[28](28-fresh.md) gets its sole value at its declaration,
which dominates the uses in its block. The exceptional holder
receives a value on **both** arms. Before those writes it has
none on either. Shared references are copied. A moved mutable
input is governed by the separate restrictions of 36. Any
extension permitting a partially initialized holder must join
occupancy and validity together.

## D1, D2, E and F · Why all three readings agree

D1 preserves the transition at the actual storage kill. A
second scan of the last uses on compiler carriers and packed
operands supplies the later demand independently. Require a
later operation through this very issue. The comparison of
whole histories includes it even between adjacent operations
with no intervening hover.

D2 [rebuilds the obligations](../src/steps/audit/contract/basis.rs)
on all visits. It compares the two derivations of the last
demand **per open issue** before taking the greatest among them.
For an entrance use the selected arm and its actual source
witness. For a completion use the called name. A retirement
continues to be charged to the close alone.

The [premise check](../src/steps/audit/contract/statements.rs)
pairs the intervals in every column with the breaks in order.
It requires exact permissions at the break and checks each
local explanation against that visit's facts. Full on one
arrival is evidence of occupancy there. It does not suffice
to assert readability. The [conclusion check](../src/steps/audit/contract/conclusion.rs)
requires the read bit precisely when all the premises allow
it, and the offered or refused assignment to agree with every
premise. A singleton must pass this check too.

For a [fork](../src/steps/audit/marks/branch/family.rs) the
grouping key is the slot and first row of the break. The
sequence comparison, active sets and disjoint margins in 43
give exactly `A(g,s)`, with matching last rows and at most
one contribution per visit. Group omitted columns too. Count
every premise independently of the list used to collect links.
Require agreement throughout, except for the alternatives in
the table. A joined explanation cannot itself serve as a
premise. These checks therefore rule out both an unsupported
alternative and an omitted one. As in 19, interpreting the
English remains a human premise.

The [grammar](../src/steps/audit/speech.rs) reads the final
explanation against that obligation, including the presence
or absence of each offer. A break must have a line sentence,
and only a break can have one. Captions still require the
precise ranges of the premises. These changes do not create
or relocate any marks. E and the geometry part of F follow
from 37–41 and 47. The [deliberate changes](../src/steps/audit/tests/paths.rs)
include selecting one true premise as the whole conclusion,
substituting a permission from the next column and moving a
possible end to the row of its issue.
