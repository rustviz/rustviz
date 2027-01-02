# What does a returned reference keep borrowed?

In [longest](30/longest.rs), follow the two dashed arrows into the call.
One reference goes to r. After the copy to q, both Strings must still be
available for the print. Try changing y before the print and after it.
In [positions](30/positions.rs), `both` always returns x. Changing y
before the copy still fails. Giving y its own lifetime in `first`
makes the same edit legal.

[Lifetime bounds](31-bounds.md) extend the equal-lifetime rule below
to directed chains and static requirements.

## Where the rule applies

**The caller needs only the checked interface.** Keep the ordinary path,
ground types, shared references and one installation per reference slot
of [steps 10](10-shared.md) and [11](11-calls.md). Add direct local
functions with unbounded input lifetimes, possibly repeated, and an
optional bare shared reference result with one such lifetime. Allow
elision. The referent is closed or `str`. Keep the earlier checks on all
other syntax, including [formatting](12-formatting.md). The caller of
`longest` qualifies even though the branch in its body does not.

The [source reader](../src/steps/written/interface.rs) takes the resolved lifetime
declaration on each outer `&`. It still visits the contents, checking for
other binders, lifetime spellings and anonymous bodies even under aliases.
The [instruction reader](../src/steps/lowered/interface.rs) requires late-bound
regions of this function. No bounds, static lifetimes, type parameters,
reference-hiding aliases, borrowed temporaries, second installations or
added methods here.

## Why the input positions are exact

**An input can transmit a borrow through the result precisely when its
formal lifetime is the output lifetime.** This is a statement about
requirements, independent of the address in the result. At each call,
rustc instantiates each bound region once, afresh. With a ground
referent, checking an argument against a formal gives just an edge from
its actual region to that instance. Checking a reference result against
the destination gives one edge from its instance to the destination
(`rustc_borrowck/src/type_check/mod.rs`, call and subtype checks on
nightly-2026-05-01). An edge A to B means that A must include B's
points. At this call each instance has the incoming argument edges for
its positions and can have only that result edge out. Eliminating these
private nodes leaves exactly the selected positions.

The [compiler walk](../src/steps/replay/loans/calls.rs) checks both ends
of each edge and its Mid point in `subset_base`. Match each operand by
position and actual temporary. Match the binder consistently in both
directions. Require a private instance, disjoint from every local and
universal and from the other calls. Check its entire incident set.
Every operand still has to survive until the call. Only the selected
ones can carry obligations beyond it through the result.

**Inside the function the same lifetime names describe a promise.**
The [boundary check](../src/steps/replay/loans.rs) matches each reference
parameter and return slot to its universal by the two equality edges.
Each admissible choice of those lifetimes must work. Distinct input
universals here have no assumed order. Returning a parameter requires
its lifetime to cover the output, a literal can supply a shorter
lifetime, and a forwarded result requires this of every selected input.
A local loan reaching a universal would be needed through destruction
or exit and is rejected. The compiler checks the promise. The drawing
follows the actual transfer to the return slot. Inside `both`, only x
is copied to the caller.

## Who still needs which borrow?

**One supplier can require several local loans.** Index each loan by
its original borrow occurrence. In [evaluation](../src/steps/values/carriers.rs)
an incoming reference or literal needs no local loan. A direct borrow
needs its own loan. A copy or block tail inherits its supplier and needs.
A call supplies a new result with the union of the needs of the selected
operands. Keep the input positions separately. In `twice`, two copies of
p give two routes to one loan. Two `&x` expressions give two loans.
This recurrence terminates in event order, even for a recursive call.

**At an insertion a loan is live exactly when a later-read reference
or waiting operand requires it.** Extend the argument of step 11 by one
induction case. The operand is used at the call. A use of the result
propagates demand through the destination and every selected edge just
proved. Thus each contributing route covers the whole interval back to
its issue. Conversely the new private regions have no other route out.
Ground drops carry no reference. A use saved for a later argument
already has a carrier at the break. There is no break inside a private
adjustment, initializer inspection or formatting operation. This leaves
the same two kinds of holder. In [forward](30/forward.rs) the waiting
argument of `see` keeps both loans. After the call only p needs x.

Check the complete set reaching each carrier by propagating actual
loan indices through the compiler's [component graph](../src/steps/replay/loans/relations.rs).
For each live interval from definition to last instruction use, include
all its issues. Check the union, including private formatting loans,
against the compiler dataflow before and after every primary effect and
at the ordinary successor. A missing end or a different reason on an
admitted body fails validation.

**The end follows the last obligation for that issue.** In
[last_use](30/last_use.rs) see the call completion for a discarded
result, the store after a call, and the inspection after a drop.
An explicit type can add an ascription there. End one loan at a time,
in issue order for ties. A later incompatible move, replacement or
storage end of *any* required owner rules out a new use. Such a use
would extend every contributing route back across that conflict.
Before the first conflict the extra demand crosses only compatible
operations. A new occupant cannot restore the old one. Retain the [first compiler conflict](45-conflicts.md)
for **each** issue through the lifetime of the receiving slot, then
take the earliest in instruction order for the stroke. In
[replace](30/longest.rs), a later use of z conflicts with both the
assignment to x and the move of y. The move happens first, even though
the diagnostic for the assignment can come first.

## What survives on the page?

**There is one result arrow or one result sign.** The [writer](../src/steps/page/describe/results.rs)
links the call, destination and selected inputs, including repeated
positions. A [forwarded result](79-joined.md) has an arrow between
the two function signs. An [unused reference](37-unused.md)
shares an existing ƒ whenever possible. Each end links
its original issue. A gap identifies the current holders. The first
conflict links the call, the other required issues and the exact cause.
The [reader](../src/steps/audit/contract/results.rs) recovers consumers
from instruction replay and checks the union, positions, links, names
and dates against the delivered marks. Changing just the second range,
or claiming the result points to x, fails the [gate](../src/steps/audit/tests.rs).

One arrow or free sign still fits a fresh track by the
[placement argument](delivery-proof.md). To bound the additional sets
before replay, a body with a reference-returning call taking at least
two reference operands must satisfy
`reference locals × whole address instructions × max(rows, locations) ≤ 1,200,000`.
Count scratch and cleanup and saturate on overflow. This bounds the
issue and carrier pairs across instructions or insertion rows.
Keep only immediate argument links and distinct issues. Never expand
the tree of all possible routes.
