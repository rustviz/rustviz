# A borrow within one part of a choice

In [can_take](25/call_on_one.rs) the left arm lends `s` to `show`.
Below the join both ways allow the move into `take`. The call on
the left has finished. In `cannot_take`, the other arm already took
the String. Now there is a drop at the closing brace on just one way.

## Rule

In the branching language of [24](24-if-let.md), let a direct
argument of a call be a shared or mutable borrow of a named ground
variable. This includes the automatic borrow of a receiver by a
method from [16](16-exclusive.md). Also allow a string literal as a
direct input. Keep the interface rules of [11](11-calls.md) and 16,
in particular one independent elided lifetime per reference input,
ground pointees and no reference result. The enclosing function
has no reference parameters or bindings. An entire argument list
has no choice, including choices several blocks down in an argument.
Its calls may nest. The call itself can occur in an arm, in the
test, in a result position, or before or after a choice. Keep the
other exclusions of 24.

A call like `show(&s)` in an arm belongs. A variable `r` that holds
`&s` until that call needs a further rule, even if it happens to
come into existence and go out of use within that arm. See the
two examples in the middle of [short_cases](25/short_cases.rs).
When a pattern in a choice binds a name, including inside a tuple
variant, give this restriction as the reason for withholding the
function. Resolve this from the binding nodes of the pattern, so a
wildcard is distinct from `_n` and a path to a unit variant is
distinct from a new name. Ordinary local declarations are unchanged.

Use the compiler, edition and resource limits of 24. Consider
ordinary completion and the default borrow checker throughout.

## A · Which issues belong to a visit?

Index the instructions by actual MIR locations, the compiler loans
by their borrow-set indices, and the events by a complete ordinary
choice word and an ordinal on it. A direct borrow supplies exactly
one input position. Apply the argument of 16 from the evaluation
of that operand to the call, including any private reborrow.
A mutable callee can change the value, leaving the same installation
in the slot. A literal supplies no local issue.

**Locality.** For each issue, the complete ordinary visits to its
reserve are exactly those to its consuming call. The stretch between
the two, including all other arguments evaluated there, has only
one ordinary continuation. Indeed the only pointer carriers here
are argument temporaries and the temporaries required to supply
them. Their syntax lies in the list. Evaluation cannot leave this
list by a jump, a new choice or an enclosing scope exit. An assertion
or another call has just one ordinary continuation. Thus the stretch
is even free of imaginary successors. This includes a borrow by a
test, which is consumed before the test branches.

[Replay](../src/steps/replay/loans.rs) must find an issue exactly
at its assignment, with the same kind, places, region, index and
point in MIR, the borrow set and the input relations. On a visit
restrict the set of *sites to account for* to actual locations
visited. Require the same count as the separate public and private
witnesses. Each witness comes from a distinct reserve instruction
on that visit. For every index require a witness on some ordinary
visit, including for a private reborrow on `*scratch`.
A hidden issue on a discarded edge would fail that last test.
The [activation check](../src/steps/replay/loans/activation.rs)
derives the actual activations from the final operands, compares
both directions of the compiler's map and requires both ends to
belong to the same visits. Sharing a return location cannot
identify two different issue sites.

This accounts for the instructions. It does **not** restrict the
regions or dataflow run to those instructions. In particular an
imaginary edge is no evidence of a second visible way and is no
excuse to discard a compiler fact.

## C · Live sets before the join

**Separation lemma.** Immediately before a dispatch, or before the
first primary effect at a join, no loan is in force. A reserve in
an arm ends on return from the corresponding call even if that
return edge goes straight to a join.

First derive demands. On every stretch of the locality lemma the
non-escaping argument proof of 16 applies. For each carrier, the
operand reads its reaching definition. The demand traverses the
actual reborrow edges and requires each loan in that chain. A
forwarded pointer used only to make the reborrow dies as a carrier,
but its issue remains required. A reference literal has an empty
chain. There is no other use of any of these pointers. In particular
no value with a lifetime is returned, placed in user storage, or
passed from a candidate to another candidate. The latest demand is
at the call and the earliest one follows the first definition.

For the converse use the **whole** inferred solution. Require all
point-specific edges and check the [propagation of origins](../src/steps/replay/loans/relations.rs)
through every component of the compiler's outlives graph, starting
with all issues in the function. No index can flow to a universal
region. For each carrier the exact set reaching its region must
be its own trail. At every visited instruction form the union of
the trails demanded by carriers there. Compare for equality with
`Borrows` in the original graph after early kills, before the primary
effect. Compare once more after that effect, adding exactly any new
issue. These equalities are over compiler indices before projecting
out private issues. Thus the argument would fail if an imaginary
edge kept even one private loan from a sibling in force here.

At dispatch the demanded set is empty by locality. Require this
explicitly. The empty candidates of [22](22-match.md) and
[24](24-if-let.md) reserve nothing. On entry to a join no carrier
on a preceding arm has a further use and no later carrier has been
defined. The same comparison therefore proves emptiness there.
This last assertion is after early kills. The set **after** the
primary call effect at the predecessor can still contain the loan.
On each ordinary transition record precisely the indices departing
between those two observations. A public departure must be explained
by the actual last use at that call. Trace each through the saved
operand. This proves both the absence and the positive release
claims, without taking a union of possible last holders or inferring
loan ends from initialization.

**A unit tail has two dates.** In [write](25/unit_methods.rs),
`push_str` returns on line 12. A statement inserted before the
closing brace can already borrow `s` mutably again. Outward
delivery of `()` waits until line 13. The same holds for the block
argument on line 26. For every non-outer unit tail replay indexes
the closing row by the identity of the tail. A call there, including
a method, consults that row for the result only. Its completion and
the last demand still come from the actual call. This corrects the
same distinction in a straight inner block.

## B · Inserting a statement

Use [the bracket](21-if.md) for each visit to a physical break.
Its root facts are constant by the same argument. A reserve does
not alter either initialization bit. For demands, narrow the left
endpoint past the saving of every argument already evaluated, as
in 16. The edit in a later argument comes after this saving, even
if the last reborrow is private. The right endpoint still precedes
the next public effect or is on the selected incoming edge. For
a direct return to a join, an insertion between the call and the
end of its arm occurs after the last demand. All other arrivals
there have the same empty demand by separation. Thus reading the
loan set after the successor's early kills is justified in this
case alone by emptiness. The initialization facts still use that
particular incoming edge.

Within the resulting interval each carrier with an issue must be
present throughout or absent throughout. Check this explicitly from
first definition and last actual use. At a break the only possible
live carrier is a saved argument. For each slot compare the ordered
list of borrowing sites, calls and kinds across *all* visits to
this break. A waiting list cannot vary. By locality its evaluation
is straight and, if begun, has begun in every such visit. The earlier
installations of its owner can vary. Require a full slot and the
same receipt as its own issue on each visit.

The ground join gives the absence, prior installation, later use
and later installation tests of 21. Apply the waiting list to those
answers. A pending shared input or reservation forbids exclusive
borrowing, moving and replacement, while allowing a shared read.
An immediate mutable input forbids all four. For a reservation check
its activation at the actual consuming call, strictly after the
proposed edit. No other edit crosses a live issue. A new short
borrow adds no later demand and does not escape its statement.
Moving or replacing a value cannot affect a later reference through
any other route, since a later issue reads that same slot and is
already a later use. This gives necessity and sufficiency by the
edit lemmas of 16 and 21. The source computation instead intersects
the four separate answers for all visits.

In [waiting](25/wait_in_arm.rs), try these edits before the two
inner declarations. Only the left permits a read. Just after each
call both sides permit an exclusive borrow. The eventual `take`
still requires the occupant.

## D and E · The account on a leg

Use the separate issue, return and combined direct marks of 16.
The source of a borrow can be a receiver. Its token identifies
that occurrence on the participating visits. A separate return
is keyed by the **same borrowing token** and its own end anchor.
The return's links include the actual call. A shared call
can have several simultaneous ends on the same variable. Indexing
by the call alone would lose the distinction in
[twice](25/shared_again.rs). A combined mark pays both obligations.
In particular the test in [before](25/call_before_choice.rs)
finishes paying for its input before the fork.

Insert the issue in event order. Place each separate release after
the last demand, before the next cut. At a common cut retain the
order of closes and fork boundaries of 21. The list rule for
combining direct inputs never passes an intervening choice. Thus
the factorization lemma still applies. No borrowed state must be
merged at a ring. Use the same pending inputs and their links for
the caption of a held slot on every visit to a break.

For each visit the [page reader](../src/steps/audit/contract.rs)
starts with its own evidence, recovers the fact from the printed
claim and links, and resolves that occurrence to the visit's issue
or return. Enforce the complete account of both, with exactly the
ordinary visits owing them. There is no equation between two local
event numbers on different visits.

## F · Where does the stroke change?

The arms of a borrow to or from a call extend 50 pixels on
either side of the owner. The sign has radius 10. Use the same
calculation as on a straight column for the outer margin of a
strip. Reserve at least 64 pixels (50 + 10 + 4) on each side
of the outermost such lane, plus any further result signs on
the right. Within this strip reserve at least 72 pixels between
axes, plus the same extra signs. This leaves at least 22 pixels
from a sign centre to the next axis. The inverse still checks
the actual signs against every parallel stroke.

Between a reserve and activation the
owner still admits a shared read, as in
[count](25/reserved_in_arm.rs). The double stroke must continue
through the last input. For a combined direct return that input
can lie in **another column**. Restore the originating column only
at that track. The [inverse](../src/steps/audit/marks/branch/lane.rs)
recovers the last input height on this visit and requires exactly
that change on this leg. With several borrows of the same owner,
only the last corresponding dot can restore the stroke. At a ring
apply the previous inverse unchanged. Slopes, continuous strokes,
arrow endpoints, ordering and alternative selection are all checked
on the actual page. Two equal captions are insufficient to identify
a mark.

The claim is conditional on the same compiler and display premises
as 16 and 21. It gives no rule for a loan carried across a fork or
join. The [examples and checks](direct.rs) are finite observations.
