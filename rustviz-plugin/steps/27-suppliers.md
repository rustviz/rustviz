# A single supplier for each reference

Compare the two functions in [read_again](27/read_again.rs).
Both make `r` point at `x`. The first takes a second address
`&x` and saves it in `q`. Now there are two loans. The second
copies `r` to `q`. It still has only one loan. On the skip in
the first function one loan ends and one remains. In the second
**no loan ends there**. The later `show(q)` still needs the only
one. The address, the holder of an address, and the permission
to borrow the owner are three different things.

## Rule

Extend the whole branching language of [25](25-calls.md), keeping
the resource limits, signature and type rules, disjoint spellings
in each active stack and the restriction against a choice inside an
argument. Use the inputs of [11](11-calls.md) and
[16](16-exclusive.md) also as parameters of the enclosing function.
For each reference local require a simple initialized let. Its value
is a shared borrow of a named ground place, a direct copy of a
shared reference or a string literal. Permit such copies as call
arguments and as statements, and permit the direct uses through a
mutable parameter of 16. Keep all choices out of reference-valued
expressions. The only new declarations inside an arm or a block
argument are subject to the same rules.

In particular the sole definition of a reference can have many uses.
It may execute on a proper subset of the ordinary walks. In contrast,
even two fresh assignments to the same binding are outside here.
There are no mutable reference locals, reference results, formatting
arguments or hidden names in this extension. The [source rule](../src/steps/written/branches.rs)
replaces the grammar of [26](26-ends.md). Every earlier member
still belongs.

Under the compiler and display premises of 16 and 21–26 the following
argument applies to every well-typed member. Use one insertion at a
time and the normal continuations only for the public account.
Retain every analysis edge for the compiler facts.

## A · Whose loan is it?

Define a supplier forest on reference-typed names and carrier
temporaries. A root is an input from the caller, a literal, or a
fresh borrow. A copy or forwarding step has one parent. Each use
of a name has one dominating definition. For an input this holds
at entry. For a let, lookup sees it only after its initializer
and until its block ends. There is no later assignment. An argument
temporary is confined to its argument list and is never an input
to a second call. Thus following parents terminates in a root.
The same *written* supplier can be reached after different earlier
choices. Its receipt on one walk must come from that very walk.
In [keep](27/more_choices.rs) this distinction applies to the
owner `x` and its incoming contents.

Apply [21's](21-if.md) induction through sequences and alternatives,
tracking the supplier at every reception. Ground values have the
same transfer and drop rules as in 25. Neither copying nor lending
a reference by itself disposes of its referent. Only ground owners
can owe a destruction. A shared input or literal can be forwarded
without a local loan. For a mutable parameter the original pointer
belongs to the caller's supply. A borrow through it has its own
local issue on the pointee, reservation and activation where
applicable. The immediate case with its extra private step of 16
is distinct. The instruction reader uses MIR places and adjustments,
identifies the actual temporaries, checks every supply path in the
outlives graph and compares the exact sets of input and locally
originating issues as in 16 and 26.

**The forest matters.** A bit may be required for several reasons
but it cannot be required through a second unrelated assignment.
A copy to a new name preserves its parent. A fresh `&x` has a new
root even when the owner and the receipt agree with those of a
previous root. For an incoming issue, the names that could keep it
in force on a continuation are fixed before the choice. New ones
need a read of an incoming name to get that original issue. The
still waiting operands of a call cannot survive dispatch by 25.
This proves the needed disjunction at a split by induction on the
remaining syntax. Use the set of all later reads of each incoming
receipt on **every** continuation with this prefix. At a physical
break a demand for a name on one continuation entails demand for
that same name on all arrivals, each with its own actual receipt.
All such arrivals can be continued that way. Otherwise the
demanding continuation itself would not have been well typed.
This reasoning does not identify two copies or two call inputs.

## C · Demand at a pattern

Use [26's backward recurrence](26-ends.md) on the entire analysis
graph. On each walk the portion for a carrier is still one initial
interval following its definition. Use and definition cannot
coincide for these pointer locals. The backwards step from any
later demanded instruction along the walk crosses no definition
before reaching the supplier. Require contiguity and the exact
access, issue, activation and CFG inventories. Each independent
late-bound input retains the formal seed of 26 as well as the use
of the saved operand. A dynamic change through a mutable parameter
does not create a new reference supplier.

At an ordinary `if` take the disjunction of both successor demands,
even with [a literal test](27/still_checked.rs). The other extreme
is a match on a wildcard alone. Even an uninitialized subject can
be mentioned there. Retain 22's requirement of an actual test.
For a pattern, use the verified direct entries and empty candidate
blocks of [22](22-match.md). Let `dᵢ` be demand for one incoming
name at entry to body `i`, including the common suffix. At the last
entry there is just `dₙ`. At each earlier candidate there is neither
a read nor a definition. Its real successor enters the body. Its
imaginary successor goes to the next candidate. Consequently its
demand is

```text
Uᵢ = dᵢ ∨ Uᵢ₊₁ = dᵢ ∨ … ∨ dₙ .
```

Apply this separately for each carrier. Take unions for the issues
in their trails. The same equation applies to the two entries of
a refutable `if let`. The impossible failure continuation of an
exhaustive enum has no use of these names. At dispatch the union
is precisely the disjunction already predicted from the syntax.
An extra imaginary step cannot append a second real body.

An incoming loan needed somewhere but absent on the chosen body
therefore has one of two precise ends. If a later candidate still
needs it, the loan reaches the chosen candidate and ends on the
real step into the body. Otherwise it ends on leaving dispatch.
In [last](27/arm_entrances.rs) the first case applies at `false`.
In `first` the second applies at `0` and `_`. The [proof](../src/steps/replay/loans.rs)
keeps the actual two locations. Both project to this arm's entrance.
The intermediate position has neither a user operation nor an
insertion. The imaginary edge is never an alternative on the page.

There can be a reversal of order here. In [middle](27/middle_way.rs)
the first body uses `q` and the last uses `r`. On the middle visit
the second issue loses its last demand on leaving dispatch. The
first issue lasts through the empty candidate because of the later
body. It loses its demand only on entering the middle body. Keep
the ordered transition witnesses with their issue identities.
After projection, order just the group at that **same entrance**
by issue. The two arrows report simultaneous public ends. No
question can distinguish their order at this entrance. Sorting
by printed row would be unsound, since two successive decisions
and their distinct entrances can all fall on that same row.

For the forward comparison freeze the inferred regions. A detour
through imaginary successors to a candidate can be replaced by
the direct edge into that candidate. The skipped empty blocks
only kill, so every bit surviving the detour survives the direct
arrival. A direct arrival itself belongs to the analysis graph.
This proves equality of the unions at ordinary positions, also
for arbitrary earlier choices, by induction and distributivity
of the transfer functions. Apply 26's separate early and primary
checks and its transition comparison. No live issue can be killed
by an incompatible primary write in a well-typed member here.
Explicit mutable inputs and reservations do have different effects
on permitted accesses. Check them by the activation proof of 16.

Along a walk every handoff contains a use immediately before the
receiving definition takes effect. An issue needs one continuous
chain of such demands from its definition to its last obligation,
and could resume after a gap only by a second supplier. Therefore
it has exactly one end on this walk. At a decision let all names
needed on entry to the decision be the departing witnesses if none
is needed on the chosen body. If any one remains, there is no end
of this issue there. Induction over successive tests puts the
transition at the **last** such decision or actual use.
In [later](27/two_tests.rs), even the first call does not release
the borrow. In [above](27/borrow_test.rs) the test itself makes a
copy, yet the end on the skip still belongs to dispatch.

## B · Restricting an edit

For a physical break use [21's full frontier](21-if.md).
For a final break just before a join, use the particular incoming
edge for initialization. Demand from the continuation is the
same for all those edges by the forest lemma. At a first break
inside an arm take demand beyond the empty candidate. At a break
within an argument, first finish saving each preceding operand
as in 25. A waiting list is straight and common to all visitors.
The other possible continuing carriers are exactly the named
ones. Check each interval throughout the bracket. A completed
inspection cannot be moved across the let. A live reference
expression cannot be redirected as a unit tail. Consequently
the insertion proof of 26 still applies to empty and coincident
arms and to the redirection of a final unit statement.

For a full ground slot use 21's later consumption and installation
conditions, with the shared, immediate mutable and reserved
restrictions of 25. If a ground owner has several live issues then
each has its own trail and any conflicting one suffices for
refusal. The demands on this owner agree on all visitors by
occurrence and holder. A demanded name is supplied everywhere,
and following its unique parents determines the same issuing site
on every arrival. Compare these lists before taking the verdicts.
With no demand, a future issue is itself a use for the test of a
move. No old loan can become needed through the new independent
ground value.

A new read or copy of a shared name requires an installed value
and a prefix free of conflicting accesses between its particular
issue and the edit. Extend the demand backwards through the unique
chain of suppliers. Before its creation the demand for the parent
at the creation is already present. If the issue comes from a
parameter or a literal there is no local owner to invalidate.
Otherwise the first conflicting event is a move, a replacement,
an immediate mutable borrow or an activation. A refill does not
erase that event. An imaginary detour cannot contribute an extra
conflict by the empty-candidate argument. Conversely with no
conflict, the only added lifetime requirement is on prefixes leading
to the new use. The fresh short borrow or copy does not feed a later
operation. No different assignment to the same carrier can connect
this demand to a new use elsewhere. This last assertion would fail
in the bridge example in [supply_limits](26/supply_limits.rs).

For the binding itself a mutable borrow also requires `mut` and
freedom from a current loan. Replacement with an independent
long-lived reference requires a writable binding. It does not
require the old reference to be usable. It creates no new use of
this issue. For a mutable parameter include the shallow replacement
rule and the two tests of access **through** the pointer from 16.
A waiting reservation on its pointee permits a read through the
parameter and prohibits moving the pointer or writing through it.
The activation is later. In [twice](27/reborrow.rs) the read
works inside the number argument and a new mutable borrow works
after the call.

These conditions give a conflicting prefix or a demanding suffix
for every refusal. Splice at the cut using 21. In the other
direction initialization, old demand, activation and destruction
are preserved except for the local effects of the proposed edit,
each accounted for above. The source intersects all answers on
each physical break, including the two through answers. Replay
takes the union of actual losses, demands and initialization facts
and checks the agreement of their witnesses. In
[separate](27/two_tests.rs) the middle break admits both short
borrows of `x`. A new use of `r` fails because of an earlier
activation. Moving `x` fails because of a later use. These are
different reasons on different sides of the frontier.

## D1 · One arrow for one end

Take the [account of 26](26-ends.md) separately for each public
issue. At an entrance, for each demanded name on the incoming side
save its definition and the occurrences that demand it. For an
issue with no demand on the outgoing side draw **one** dashed
return from the first such name in declaration order. Link the
arm, the borrowing occurrence, every such name and its demanding
occurrences. Name them all. A second incoming name for this issue
does not owe another return. Two independent issues ending here
owe two returns. [One and both](27/pair_of_names.rs) have the
same declarations and final uses, and different obligations.
The same rule of counting issues applies to a last call, regardless
of how many operands it receives. For simultaneous ends, the claim
that another borrow remains refers to the set **after all the
ends at this operation**. Order the returns by issue within that
operation, restoring the owner's stroke only as the restrictions
lift.

Two facts give the factorization at every common part of the page.

1. For a named issue the future reads, their names and their
   ancestry depend only on the remaining syntax and enclosing
   selections. Every prefix reaching here can continue with the
   same suffix. At a use, whether an issue can continue is a
   disjunction over those suffixes. An end at a dispatch belongs
   to all the visits entering that arm and an end at a use belongs
   to all visits executing the use. For a direct or private call
   input apply the corresponding fact of 25. In particular the
   condition about another live issue is constant over the visits
   to the end. A loan local to just one earlier arm has no carrier
   left here.
2. Earlier losses can differ at a common occurrence. A replacement
   or call can be a first conflict for a name on some arrivals and
   a further conflict on others. Take the union of the names first
   losing a permission at this occurrence. All other visits for
   each such name have already lost it by the forest lemma. A
   reference with a lost permission cannot acquire a new address.
   Thus one stop there has the same effect on the shared stroke
   as meeting the per-visit strokes after their separate stops.

Consequently order public actions, ends and boundaries by 26
even at coincident cuts. Allocate a fresh track to each additional
arrow. Include a column in the split when only its permission
changes. The demanded state of an outer loan on entry to a common
suffix is constant by (1). The reference to its owner is usable
only on the intersection given by (2). Ground availability is
still the intersection of 21. These are exactly the strokes
needed beyond each ring. No meet of different active suppliers
is required.

## E · What the student can read

For the description at a break retain the names of the demanding
carriers and all the links to the suppliers and waiting operands.
Several operands of one call can contribute one call name. Count
distinct issues separately from those names. On each visit take
the latest end among the loans currently in force on the slot.
Give the sorted distinct rows of **these** ends across visits.
This is the date of the last of those loans. It makes no promise
about a new loan starting later. Use one date, two alternatives
or an upper bound ending in “or earlier”. The links still contain
the distinct last anchors. A date on the skip is the last row
of the test. For a written arm use its body entrance. The
independent point of death in the analysis graph can differ
between those arms even when both share a printed row.

At a lost reference combine its first conflicts as in 26. Use
the original issuing occurrence even after a copy or a refill.
In [same](27/same_owner.rs) moving `x` out to supply its own
replacement invalidates `r` on the left. Both visits again have
a String. Only one still permits reading `r`. Preserve every first
conflict link even when several dates coincide. At a borrow through
a mutable parameter distinguish the place of the pointer and the
place it points to. A two-phase reservation puts the restriction
of 16 on the latter and separately prevents moving the former.

## D2 and F · The inverse

In addition to the [per-visit contract](../src/steps/audit/contract.rs)
and the track and stroke checks of 26, the [family reader](../src/steps/audit/marks/branch/family.rs)
fixes a dispatch and considers every history with that prefix.
From its reads of prior receipts it builds a relation from issue
and receiving name to the exact set of uses, keyed by source byte.
Restrict this relation also to the selected arm. For every earlier
issue require equality between presence in each relation and being
open on the corresponding side of dispatch. Require an entrance
end precisely for a nonempty incoming relation with no outgoing
entry. Consume the entire incoming relation in that case. This
proves by exhaustion of the two projections that an omitted
second copy, an invented departure or a return for a loan that
continues through another name cannot be accounted for by the
right number of arrows alone.

Resolve the support, identity, endpoints and links of each
actual mark. A return key contains both the borrowing occurrence
and the end anchor. For simultaneous ends the first components
are different. For different ends of one issue the second
components are different since each names the particular arm or
use. Preserve 25's distinct combined form for a direct input.
The actual selection links must cover the recovered relation,
including uses in sibling arms, without adding these siblings
to the visits executing the mark. Check the complete holder
lists at breaks, independent last dates and cause sets, and the
certainty of the refusal. Read the permission changes, following
each printed leg in every affected column between the same pair
of rings. The activation track, possibly in another column, is
still checked by 25. For every new end the horizontal segment
between columns occupies its own track and has the endpoints
of the corresponding visit. The spacing, crossing and shoulder
conditions of 21 and 25 apply unchanged. No new sloping segment
is attached to a return.

The restrictions of these readings to the ordered choices recover
each public obligation above with its original support, including
the unresolved alternatives at an unselected break. Conversely
every mark must pay such an obligation. This establishes the
left inverse on the public account under the same display and
interaction assumptions. It does not recover private compiler
temporaries from the picture. The [examples](suppliers.rs) test
the difference between copies and separate issues, the candidate
equation, a later fork, a saved reborrow and first losses. The
induction over the grammar, including the absence of a second
supplier, is needed for the general result.
