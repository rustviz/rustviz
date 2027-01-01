# Reading a name on more than one way

In [different](29/last_on_a_leg.rs) one arrow back is on L5.
It is the right place for that end. Saying simply that `r`
has no use after L5 would be false. The call on L7 reads `r`.
In [copied](29/where_q_came_from.rs) the name keeping `x`
borrowed at the test is `q`. To find the actual borrow the
student must be able to follow `q` to `r` and `r` to `&x`.

This is a refinement of [27](27-suppliers.md) with the same
interpretation of a visit, a physical break, a loan and a
holder. It also applies to the pair of fresh suppliers of
[28](28-fresh.md) and the positions of [29](29-stored.md).
The [first conflict check](29-conflicts.md) is in force.
The scope rule below recovers a class of functions previously
excluded by the implementation. The other refinements change
what a reader can learn at a mark or from an omission.

## A · When a name enters lookup

Keep the rule of one active declaration per spelling on an
individual stack in a function with choices. Give bindings their
column numbers in order of declaration **tokens**. Resolve each
use by its HIR binding. For the active stack test, associate
to each binding the half-open interval from completion of the
declaration to the end of its block. Parameters belong to the
body and have already entered by its opening brace. In particular
a local first enters after evaluation of its initializer, if
any. An earlier write of the value directly to the destination
of an initializer cannot introduce that name in lookup.

For any two intervals of the same spelling that intersect,
both declarations belong to one stack at the second entry.
Indeed, block intervals are nested or disjoint. Entry intervals
are suffixes of their blocks. In disjoint alternatives there
is no overlap. In one block or a nested pair, intersection
requires that the older declaration have completed and its block
still be open at the later entry. Every written arm under
consideration has a visit. Conversely a common stack places
both entries before the end of the earlier interval. Thus
sorting by **completion** and comparing with the previous end
for each spelling is exact. The first failed comparison is
a witness. Before it, the ends for each spelling increase.
The [test](../src/steps/written/branches.rs) uses the resolved
name, so two spellings of a raw identifier obey the same test.

In [two_names](29/after_the_block.rs), `r₂` enters and leaves
before `r₁` enters. In `at_once` the parameter is still there.
The two lets in `different_blocks` may even use the spelling of
the destination of the whole block. Numbering them earlier
would change which source token identifies a column.

## B and C · Lookup and receipt identity

Here is a reduction for the newly admitted cases. Give the
affected declarations pairwise fresh names, chosen to avoid
capture, and rename their resolved uses. All other rules are
equivariant under this renaming, up to the induced translation
of lexical offsets. In particular the type and position of every
local stay fixed. Source and instruction traces still pair each
declaration token with the corresponding MIR local. Lookup of
any active column at a proposed break selects the same binding
by the interval lemma. Reads, takes, borrows and writes proposed
there therefore impose the same constraints. A destination
already receiving a value in an initializer has no new break
at which the student could use it by name. This preserves the
statement frontiers of [21](21-if.md) and the loan frontiers of
27. Drops, demand, activation, storage order and loss by first
conflict are independent of spelling. Apply the former B and C
to the fresh version and transport the conclusions back.
Equivalently, in their inductive arguments the only lookup
premise needed at each cut is uniqueness in the active stack.

In particular a named read always identifies a **slot**. Equal
letters on two columns cannot supply the same read. The causal
question at a lost reference is still answered separately for
each visit before any grouping for display.

## D1 and E · The information owed at a mark

**Named end.** Let `L(s)` be the maximum physical row of a read
of slot `s` in the family, or zero if absent. For an end
attributed to the named holder `s` on row `i`, qualify the
sentence with “On this way” exactly when `L(s) > i`. In this
class a later read of this reference on the same visit would
require its supplier, contradicting finality. A later read on
another visit can be of the very same slot. There is at most
one supplier to a name on the visit and no reassignment of that
name. In the two-supplier case the common end is a call.
The named reads at issue here are the explicit copy events,
including a copy for a waiting call. A compiler inspection of
a new reference can supply the end itself. There is no later
such inspection of the same installation. Formatting that could
take a reference to a reference is excluded in the branching
class. A later occurrence on the same row does not falsify a
statement about **later rows**. Numbering visible rows preserves
order on all these sites.

For an end on entry to an arm keep the unconditional qualifier
of 27. The arm body can begin many tracks below the opening of
the fork. In an implicit skip its entrance is at the test.
A call end makes its own statement about returning from the call.

**Joined loss.** At one physical break take the first conflict
of each contributing visit, or absence. Every actual conflict
keeps its own link. The displayed predicate is one of move,
reassignment, end of scope and mutable borrow. A written `&mut`
and activation of a reserved borrow both entail the last
predicate, though the dates are established differently.
Take the distinct dates **within each predicate**, in increasing
order. Put the groups in order of first date, preserving
encounter order for a tie. Use the date convention of 26,
including the upper bound for more than two dates. Use “may
have” when some contributing visit has no such obstacle. The
disjunction describes first obstacles and allows subsequent
actions. On [L4](29/one_verb.rs) two different sites entail
one dated proposition. [Three arms](29/may_change.rs) can
contribute three sites, two verbs and a fourth way keeping
the reference usable. The answer to an edit below the join
still meets all four verdicts.

**Supplier links.** At a break on a borrowed owner keep the
original links to the holders, waiting operands and last
anchors. Add the following finite set. For each demand take
the current reference receipt, or the receipt used to prepare
the argument. A direct argument borrow already links the
issuing token. For each receipt link the binding of that name
and the written operand of its installation. At a copied
operand continue with the previous receipt. At the borrow
finish. A formatting argument on a straight path can keep an
older loan through a reference, as well as its own direct
borrow. Follow the receipt for the older one.

The relation is a forest under the unique-producer property.
Every predecessor is strictly earlier. Induction on the
receipt gives precisely the chain of transmissions ending at
the demanding carrier. Taking the union includes shared
prefixes once and excludes any sibling copy without a demand.
Two fresh borrows of the same owner still have different
source tokens. At a common break take the union over the
contributing visits. The last anchors and the links to
possible moves retain their separate obligations. The
[description](../src/steps/page/describe.rs) visits each
receipt at most once per explanation. Removing any of the
three links on the way from `q` to its borrow in `copied`
loses evidence. See also [a saved copy](29/waiting_copy.rs).

## D2 and F · Reading the page back

The page reader takes the [instruction histories](../src/steps/audit/mod.rs)
and indexes the latest source token of each read. It checks
the qualifier at each actual last use against this index.
The writer took the maximum event row. The checked places
give equality of these two row numbers for the reads above.
The [family](../src/steps/audit/marks/branch/family.rs)
collects a set of observed dates for each predicate, checks
which visits lost the use and keeps the unrelated obligation
for each link. [Reading the words](../src/steps/audit/captions.rs)
checks certainty, verb, ordered dates, endpoints and number
of descriptions. No date can replace a second link.

For supply, the [inverse](../src/steps/audit/contract.rs)
starts from all receipts needed at a break and processes
the greatest remaining one. Require its actual issuing index,
slot and write. Replace a copy by its earlier receipt with
the same required index. Only a borrow at that index can
discharge the requirement. Shared predecessors must agree
on the index. At each step the links already collected and
the chains still required have exactly the same union as
the original chains. Strict descent proves termination.
Check the actual links in browser coordinates, including
the two-site case at a fresh join. Thus equal words on
`x` cannot hide exchanging `let q = r;` for `let q = &x;`.
The meaning of every track, stroke, extent and support
remains that of the earlier steps.

**Notices.** For a reference with two written sources or a
choice inside an argument, keep the specific reason for
the functions stopped there. A source here means a written
occurrence, so two `&a` expressions count separately. For a
direct call the operand context extends into its argument
blocks and calculations. A delayed declaration alone gives
no evidence of two suppliers. The [independent check](../src/steps/audit/choices.rs)
requires the claimed fact in that body. It visits typed HIR,
observing entry to actual arguments, a reference choice
with multiple arms or repeated installations keyed by HIR
binding identity, counting a parameter as initialized.
It checks the three sentences and the exact lists of
affected functions. This is an existential claim about
a construct in the function. It says nothing about whether
removing that construct alone would suffice for admission.

The [driver tests](suppliers.rs), [page tests](page.rs)
and [altered pages](../src/steps/audit/tests.rs) distinguish
these obligations. As before, the claims about edits
concern one body and the specified ordinary continuations.
No result here establishes that a physical file has only
one compiler instance or that a student will notice every
underline.
