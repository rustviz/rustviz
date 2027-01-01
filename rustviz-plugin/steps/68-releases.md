# Two arms, one end

[Two of the three arms](68/teams.rs) borrow `red`. On line
7 exactly one of those borrows can end on any one visit.
Put one dot at `red` with the two issuing occurrences. One
arrow leads to it from `score`. Compare `duplicate` in
[several ends](68/several_ends.rs). Here **each** visit
owes two returns to `a` at the same call. Both are due.
Even the number of returns is therefore a question about
incidence.

There are three sets to keep apart. Look at `maybe` in
[changed_base](68/changed_base.rs) on line 16.

* Both visits pass the last operation on `p`.
* Both owe the end of the restriction on `a`. Only the
  visit through the assignment on line 13 owes one on `b`.
* Only the skip brings back the actual address of `a`
  through `p`. On the other visit the same use of `p`
  keeps the first borrow by lifetime alone.

Draw an owner dot on both visits for `a`, a return from `p`
to `a` on the skip and a return from `p` to `b` on the other
visit. A return arrow carries no value. The restriction
and its evidence must be present even where the arrow is
absent.

## Rule

Keep the language, hypotheses and histories of
[68](68-receipts.md), including the
[switch rule](68-entrances.md). A, B, C and D1 are unchanged.
The following replaces the grouping of separate releases in
[67](67-carriers.md) for D2, E and F. Keep the rules for
a direct borrow paid at the call itself, an obligation on
a closing dot and the last operation of a caller lifetime.
Keep the two tips of [28](28-fresh.md) for two **different**
owners and the single eligible call. When the owners agree,
use the ordinary rule below.

**Claim.** Every visible end on each word still has exactly
one payment. On projection it has the same operation, reason,
issuing occurrence, supporting links, actual transfer if any
and relation to the ancestors of that issue. Endpoints at
one operation may share a mark across visits exactly as
specified below. For a given column and operation, with one
issue per paying visit, the same mode, holder role, cause
and no intervening dependency cycle through that column,
the alternative occurrences have one owner dot. In particular
the two arms borrowing `red` cannot generate two successive
strokes suggesting that it remains borrowed after the first
return.

## D2 and E · Aligning obligations

A **date** is the operation after which the end is due.
Identify a read, load, store, destruction through a pointer,
assignment or mention by its kind and written place. Use
the callee occurrence for a completion, the declaration
for an inspection or retirement, and the specific edge of
the specific choice for an entrance. These are unique on
a word by the correspondence of 36 and 43, even on a row
with several operations or at a cut with several empty
bodies. The [writer](../src/steps/page/branch/table/position.rs)
uses the written position and the enclosing arm. The
[second derivation](../src/steps/audit/contract/loans/order.rs)
uses full extents, including the extent of a choice at an
entrance. Restricting the ordinary evaluation order with
arms laid out in written order to any one word gives its
dates in order.

### Simultaneous ends

At the same date require a child to be paid before its
ancestor. Follow the actual parent links, including the
operand behind a formatting borrow, through any intermediates
ending elsewhere. For each word include the edge from an
issue to the first such simultaneous ancestor, when it
exists. Name an issue by its written borrowing occurrence.
Edges of the union over words still point strictly backwards
in the evaluation order. The cyclic constraints on
declarations used in the lifetime calculation play no part
in this assertion.

For precision, fix a total rank `r` extending these edges
as in 67. For each site take the greatest number of public
issues preceding it on any visit, breaking ties by byte.
An actual parent precedes its child strictly in this order.
Indeed take a prefix attaining the maximum for the parent
and continue as on the visit to the child. The structured
choices permit this concatenation and the count increases.
Make a root list of sites reached without a parent and
a child list for each parent, using this order. The
[writer](../src/steps/page/branch/order.rs) visits each
site once in depth first order and numbers at exit.
There is no edge to an active ancestor in this traversal.
Hence the numbering puts each child before every parent.

The reader assigns instead the lexicographically least
route to each site in increasing order of its preceding
count and byte. Write the ranks in that order along the
route and finish it with a symbol greater than every rank.
This convention puts a continuation before its prefix.
Taking the least parent route and replacing its last
symbol by the child's rank and the final symbol gives
the least route to that child. Even in a comparison with
a proper prefix, the next intermediate parent is smaller
than the child. For the same reason, if a site can also
appear as a root, the route through an earlier parent wins.
The first descent to any site in the traversal is by the
least route. Skipping another descent to a visited site
cannot change a least route to a descendant, since the
earlier route can be extended in its place. Sorting the
routes with this final symbol therefore recovers `r`.

If for each owner the nonempty sets of due sites on the
different visits are identical, use `r` as the layer.
Equivalently all sites for that owner have the same
nonempty set of paying visits. Otherwise ordering by
site alone would separate even mutually exclusive
returns. For example in `parallel` the two independent
assignments occur in opposite orders. Use the following
layers for the whole date.

1. Project the edges onto their owner columns. Write `n(x)`
   for the number of different columns from which `x` is
   reachable, including itself. Along every edge `i → j`
   the predecessor set at the owner of `i` is included in
   that at the owner of `j`. Equality holds precisely for
   an edge within a strongly connected component.
2. Keep only the edges with equal counts, on **issuing
   occurrences** again. Let `h(j)` be the longest length
   of a path ending at `j` in this graph, zero for an
   isolated site. It exists because `r` increases.
   Use the pair `(n(owner(j)), h(j))` as the layer.

Every required precedence increases the layer strictly,
by its first component or its second. Away from cycles
all sites of one column therefore have one layer. The
reader counts by sending each dependent column to its
reachable ancestors, marking on first arrival. The writer
counts by searching backwards from each ancestor. These
count the same ordered pairs. In `r` order one computes
heights from incoming edges and the other forwards the
attained heights to all successors. Induction in this
order gives the stated maximum in both cases.

In `reversed` the chain to `a` ends in order `q, p, a`
and that to `b` in order `p, q, b`. Contracting both `p`s
and both `q`s unconditionally would require each to be
first. The second component is needed even though no
visit has a cycle of actual suppliers.

### From order to matching

At one date sort by layer, owner, mode including indirection,
and form, with final ties in `r` order. The forms distinguish
a named end (including its slot), a completion, an owner
alone and a direct argument. Use the same named form for
a last need of a lifetime and the corresponding actual
holder, and likewise for a call. At an entrance the first
departing name gives the slot. Count from zero **on each
visit** within a fixed key before the final tie. The resulting
ordinal, together with that key and the date, is the position
of the payment. Thus two simultaneous loans on one word
cannot pay one position. Different local numbers on different
words need not distinguish them.

At a position group the same reason, including the displayed
owner, mode, last names, qualification, row and end anchor.
Set aside the clause on what remains borrowed and the issuing
sites. For an arrow the endpoints are fixed by this information.
In particular the same completion fixes the call sign. On
an entrance all the departed names must have the stated
address in their supplying chains to warrant the transfer
from the first. An obligation by lifetime alone still has an
owner and an end. The [writer](../src/steps/page/branch/table/paint/release.rs)
compares the actual arrows whenever present. The
[reader](../src/steps/audit/marks/branch/family/payments.rs)
starts at the owner changes and finds any corresponding
transfer in each individual contract.

Within the run between ordinary marks add an edge for every
consecutive pair on every visit. Contract just the groups
above. This graph is acyclic. Every edge increases the
common date order or, on a tie, the common position order.
Different reasons at the same position can never both
be required on one visit. Consequently the writer can take
all the groups in topological order. All the charges for
one group occur in this same run since the operation, its
containing arms and the surrounding ordinary marks agree
at that occurrence. The priority of ordinary controls and
the rules for direct and storage payments remain those of
37 and 67. In particular no break is inserted between
two ends of a simultaneous run.

The per-visit orders have no ties and no lost members.
The reader compares each component of the checked contracts
in this order on the actual heights. This proves the
payment claim, including existence of the common dot in
the stated case. With two different sites in that case
their visit sets differ, the second layer rule applies,
and they agree at ordinal zero. With one site all visits
have the same layer in either rule.

### Reasons and strokes

A last need may be the lifetime alone. Check the same
absence of a later use before the next installation as
for an actual holder in 68. For a saved argument require
its own operand and the corresponding completed call. The
end sentence can therefore name the return even without
a returning arrow. At replacement name a recipient only if
the linked write directly received this issue before the
replacement. This states what the borrow was made for,
without implying a current address. Otherwise give the
issue date. When a date has several separate payments of
the same mode at one owner, include the relevant issuing
lines to distinguish them. The complete token evidence
remains available even on a single line.

Keep the final clause of 67. After subtracting **all**
ends at this date, a categorical assertion that a place
remains borrowed needs that place on every arrival,
including the visits omitted from the payment. For each
glyph include the clause if some visit paying it still
has the corresponding restriction. The writer intersects
over the crossing and folds the individual clauses within
the support of that glyph. The reader checks which paying
words have the survivor and directly tests the other
arrivals at the same operation. The two derive the same
qualification, even when a sender has fewer visits than
the owner.

For every constituent change update the stroke on just
that word. Apply all the owner changes, and only the sender
changes with a transfer. At each outgoing strand meet
over the whole crossing, keeping the states of the other
visits. Induction on the topological order proves that the
result is exactly the meet of the corresponding prefixes.
Thus no restriction vanishes early on a visit that still
owes it. The answer at a break is still for every arrival.

## F · Recovering the incidences

Use the arms of 34. Read an owner dot on its selected
visits. A sending dot or function sign and the return
arrow select exactly the subset with a transfer. Check
that subset against the contracts and verify both ports
and the track before charging their common height to the
owner's full set. Keep the exclusion of a second action
from that track.

With uniform links and equal endpoint sets, read the
ordinary `ReleaseAt`. Otherwise read
[`ReleaseOn`](../docs/element-ids.md), keyed by the
issuing and anchor offsets and lowest bit on the **owner**
dot. The key is common to the whole payment. That visit
has only one end of that issue. Within each mark read
the lists of linked sites for **its** visits, in increasing
bit order. Each starts with the end anchor and its
particular issue. The anchor cannot occur again in one
list by the rule for adding related sites, checked also
by the reader. Thus even repeating one identical list
for two bits is uniquely decodable. For a bit common to
two marks the two recovered lists must agree. Compare
`swap` and `leave` in [same_end](68/same_end.rs) at a
call and at an implicit skip.

Projection now gives precisely the individual obligations,
even when a whole set of highlights could have survived a
permutation of two visits' evidence. Conversely the
construction uses every member once at its recovered
position. This proves the inverse on public claims and
links. The checks of 43 on visibility, hit areas and dates
still apply. See the [driver examples](page/releases.rs),
[installed reader](../../rustviz-lib/tests/common/page/releases.rs)
and [alterations](../src/steps/audit/tests/paths.rs).

There is no enumeration of routes in the ordering algorithm.
A site keeps one least route. Each end adds at most one
simultaneous edge per visit. For each date, each search
for the count marks a column once and examines its incident
edges once. Summed over dates this is at most the number
of columns times the total number of end incidences and
edges, up to map costs. The number of distinct public issues
on a word is bounded by its issuing instructions. The grid
and ancestry charges of 67 cover columns times instructions
times visits and the supplying paths. Link lists charge
their actual incidences on the words, with at most 64
copies at one position. The same size and publication
limits apply separately to each function. This argument
gives a bound and an inverse. How readily a student follows
a long chain of reborrows remains an empirical question.

## Checking obstructions in the installed page

An extra read of `score` after line 8 in [points](68/teams.rs)
extends three issues. The immutable uses of `red` and `blue`
in the print both conflict. At `red` the pinned compiler's
`check_access_for_conflict` stops at the first incompatible
borrow. Consequently it gives two errors, one with a single
one of the two possible sites for `red`. Counting diagnostic
labels alone cannot test all three pairs.

The [additional controls](../../rustviz-lib/tests/common/page/loans/edits/alternatives.rs)
start from the public supplying arrows, checking disjoint
visits for the several origins of the **same** place at
the very same intervening access. Require the original edit
to fail there with an actual issuing occurrence. Isolate
each of these alternatives, including the one reported
originally. At the other issuing operands only, give the
borrow a fresh place of the same type, keeping the lookup of
the original name. The new program must compile before
adding the read. Upon insertion require the original list
of primary sites and codes, and the diagnostic linking this
individual retained occurrence, the intervening access and
the new use. Compare [these other examples](68/shared_obstacle.rs)
with two or three issuing tokens. These are additional
compiler tests of the pairs. The proof of each pair **in
the original program** still uses the two complete histories
and the independent page check.
