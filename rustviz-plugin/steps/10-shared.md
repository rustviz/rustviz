# Shared references across statements

This step treats named holders. [Calls](11-calls.md) add waiting
arguments and a separate end for a direct borrow by a function.
[Checking the holders](44-holders.md) includes copies of a call result.

**One reference binding has one supplier.** Follow `r`, `q` and
`s` in [copies](10/copies.rs). They are separate variables. They
start at one occurrence of `&x`. In `separate`, two occurrences
borrow the same value independently.

## The boundary

The [source reader](../src/steps/written.rs) admits one layer of
immutable reference to a [value from the previous steps](1-membership.md),
and `&str` from a parameter or string literal. An address takes an
initialized whole variable and supplies a reference variable. A
reference can be copied, including through a block tail. The binding
can be mutable. A parameter counts as installed at entry. An empty
declaration permits one later installation. The [instruction reader](../src/steps/lowered.rs)
also counts definitions, including definitions of temporary references.

See [inputs](10/inputs.rs). Only the distinct implicit lifetimes of
reference parameters are allowed. Check their HIR parameters and
bound signature regions. A written reference type shows its outer
`&` directly or uses inference. Plain aliases of ground types still
work. Check the signature, annotations and paths before normalizing
their types. A lifetime or a constant argument can disappear from
the normalized type. Check lifetime declarations as well as uses.
For instance, `for<'a> fn(i32)` declares an unused lifetime that
can vanish when resolving an associated type.
In [nested](5/nested.rs) both enclosing functions
contain a constant argument. Each nested function is still considered
on its own. Exclude written lifetimes, constant arguments, bounds, written dereferences,
mutable or nested references, addresses of temporaries, changing
`&String` to `&str`, passing references to ordinary calls and returning
references. This step uses the pinned compiler's default borrow checker.

The compiler may implement a typed copy as a reborrow. Require a
built-in dereference and immediate shared borrow of the same pointee,
or no adjustment. In MIR the projected address must have exactly one
dereference of a shared reference. Rustc's `PlaceExt::ignore_borrow`
excludes this projection from the borrow set. The result designates
the same place. Require the region constraint from the supplier to
this reborrow and a path from there to the receiver. This also accounts
for the temporaries in the first assignment in `later`.

## What does r denote?

**Following a reference back through its receipts terminates at one
input, literal or local loan.** In [source order](../src/steps/values/carriers.rs),
a parameter and literal supply their own origins. An address records
the source slot and its current receipt. Copying inherits the earlier
origin. Every step goes strictly backwards. Neither an overwrite of
the source nor a new declaration with the same name redirects a copy.

## Who keeps x borrowed?

**At an offered insertion, a local loan is live exactly when at least
one of its named holders is read later.** Work backwards from each
use to the only definition of that holder. On the single ordinary
path, the reference must be available at each intervening point.
If a later copy continues to need the loan, the copy itself uses its
supplier. This joins their intervals at the copy. Sibling demands
combine by union. The backward scan lists the current holders with a
future use, even [behind a newer declaration](10/hidden.rs).

For the converse, a shared store can transmit demand back to its
supplier. Its ground pointee has no regions of its own. An inferred
local region has no second supplying definition, external bound,
returned reference or other consumer to extend its demand. A type
ascription can equate fresh regions for this same value. A scratch
reference is consumed in the transfer. A let also has a final
compiler inspection. There is no place to insert between the nonunit
tail, inner destruction and that inspection. In [after](10/expiry.rs)
the unused borrow therefore ends on line 7 after the drop of y.
A later first assignment has no such inspection.

**The compiler independently identifies each issue and its final
obligation.** [Replay](../src/steps/replay/loans.rs) follows MIR
definitions and operands. Match each whole-place issue to its borrow
set index, region, location and input fact. A parameter region is
tied both ways to its own universal region. A literal starts at
the region in the constant's type. Check each path to a local.

**An unrelated loan cannot be waiting for a later use of this
reference.** [Check the full outlives graph](../src/steps/replay/loans/relations.rs),
including edges outside those paths. Regions in one strongly
connected component outlive each other. Start at each issuing region.
Propagate through the components with predecessors first. At each
step the incoming sets have already arrived. It suffices to remember
zero, a single issue, or several since union never loses a member.
Require exactly the reference's own local issue at every carrier,
or none for a parameter or literal. No local issue may reach a
universal region. A path in the recorded facts must also follow
the compiler's graph, allowing equality within a component.

**The last uses are individual, even when they overlap.** Compare the
definitions, uses and drops in the input facts with a visit of the
actual instructions, including inspections and type ascriptions.
Each use must have a reaching definition. Check both points of
each instruction and each step to the next one against rustc's
control-flow edges from entry through return. On each normal
instruction compare the set carried through it with rustc's
`Borrows` dataflow before the primary effect and again after generation.
Reject a hole in a loan. Bound each insertion by the surrounding
instructions and storage ends. Require the same live carriers
throughout those bounds. Compare the resulting history with the
source prediction, including every negative answer.

## Could I use it again?

**Ending a loan can restore access to x while r remains usable.**
For the selected declaration take the [earlier questions](2-values.md)
and add these conditions.

* Reading a full reference requires that its original value has never
  moved, been replaced or left storage since the issue. Such a read
  extends demand back along its unique chain. Without a conflict, all
  intervening operations on the target are compatible shared uses.
  With a conflict the extension would cross it. Refilling the target
  does not repair an old reference.
* A temporary mutable borrow of a readable mutable slot requires no
  outstanding loan on that slot. Taking a String also requires no
  outstanding loan and no future demand on its receipt. A future
  address needs that value even if the resulting reference goes unused.
* Assignment requires no outstanding loan on the destination. As
  before, it must be mutable or have no other installation. This tests
  writing a suitable independent value, which never reads a stale
  reference and need not belong to the lesson.

## What reaches the page?

**Every local loan adds one dashed arrow out and one back.** Its issue
is charged like a named read. Its end has a separate track after its
last obligation, even on the same row. The end transfers no value
and destroys none. Another loan on the same receipt keeps the double
line. A hidden owner keeps round dots. The first invalidation splits a
reference's stroke at the exact height of the conflicting effect.

The [drawing](../src/steps/page/describe.rs) uses the source history.
The [reader](../src/steps/audit/contract.rs) works from compiler
replay, checks the same obligations on the serialized marks and
measures the actual endpoints before checking the strokes. The
[delivery tests](../../rustviz-lib/tests/common/page.rs) also insert a
discarded reference use. A rejection at an earlier conflict requires
the exact issuing occurrence, that conflict and the inserted use in
the diagnostic. Tests compile the edited programs without running them.
