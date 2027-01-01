# When does a mutable borrow become exclusive?

In [count](16/reservations.rs) follow the three dashed arrows on
line 4. Rust saves a place for `push`. It can still lend the vector
to `len`. Only once it has the number does `push` get exclusive use.
In `immediate`, try the same read of s above line 31. This time a
written `&mut s` has already excluded it.

## Which programs?

Extend [whole values](13-wholes.md) and [calls](11-calls.md) by
the following rule. A mutable reference can enter as a parameter or
supply a call argument directly. It points to one ground value T.
There is one layer and no lifetime inside T. A program function
whose signature has **a mutable input** needs one independent elided
lifetime per reference input and a ground result. Passing a mutable
pointer to an entirely shared signature can also create a reborrow.
In this case require a ground result but allow the shared inputs
to use the [same lifetime](31-bounds.md). Keep the straight path,
source and size conditions of the preceding steps.

* Pass `&mut x` for a named ground x to an input of type `&mut T`.
  Pass a parameter `r: &mut T` to such an input or to `&T`. The
  only implicit conversion of r dereferences it once and borrows
  that same T. Other arguments can still be entire blocks.
* Allow `len` on a String or Vec, `clone` on a String, `push_str`
  on a String with an ordinary `&str` argument, and `push` on a Vec
  with an element of its ground type. The receiver is a name of
  the value or a mutable parameter pointing to it. Admit the
  zero-argument `String::new` alongside `String::from` on a literal.
  These are resolved operations. A spelling alone admits none.
* A silent input to a calculation must still describe the contents
  at delivery. Count any intervening call borrowing its slot mutably
  as a possible change, even if the call body happens to do nothing.
  Compare `before` and `after` in [contents](16/contents.rs).

The additions here exclude mutable local references, explicit
dereferences, addressing a temporary written by the programmer,
a mutable reference as a formatting argument, and a change of
pointee type. For `s.push_str(&s.clone());`, the [conversion](34-coercions.md)
and the [temporary](42-temporary.md) explain the additional reference
and the drop. See append at the end of [contents](16/contents.rs).

## A · What is borrowed?

Fix the pinned compiler, default NLL and the ordinary continuation
of [the instruction argument](3-instructions.md). Interpret a result
or a return from a call only on the successful edge. A callee with
an admissible interface may have a body outside the lesson.

**Distinguish a slot, its installation and the value behind a
pointer.** A mutable pointer is movable and has no destructor.
The transfer into its parameter is by value. At a call the value
passed can itself be a reborrow. No extension of a pointer's loan
installs a new pointer in its binding. On normal return from a call
that borrowed an owner mutably, that owner is still initialized.
Its contents might differ, even if no place assignment in the caller
mentions it. There is no claim about an append, a change in length,
a particular discriminant, preservation of an allocation, or
destruction inside the callee.

[Check initialization](../src/steps/replay/places.rs) against rustc's
`MoveData`, `MaybeUninitializedPlaces` and `EverInitializedPlaces`
on the analysis body. A named root has no child move paths here.
Index initializations and moves by the cut following each instruction,
placing an argument at entry and a call destination on its normal
edge. Consume exactly that inventory along the path. By induction,
an installation fills the root and records an initialization index.
A move or retained drop empties it and leaves the initialization
witness. A replacement fills it again. Storage death removes the
contents and clears the initialization set for that local. Compare
occupancy and every initialization index before each primary
effect, including at silent points, and on each successful edge.
This argument is per activation of storage on a chain. See
[the join lemma](21-if.md) for the general check, of which this
is the singleton case. A pointer dereference in a borrow cannot move
from either root. Check the [retained drops](13-wholes.md) separately.

**The public issue and the loan that activates can be different.**
Write `D` for a direct issue, `P` for a borrow through a pointer,
and `a` for the private pointer produced by `&mut x`. For the
additional operands the correspondence is as follows.

| Operand | First issue | Further issue | Activation |
|---|---|---|---|
| `f(&mut x)` | D on x, immediate | P on `*a`, reserved | on `*a` at f |
| `f(r)` taking `&mut T` | P on `*r`, reserved | none | on `*r` at f |
| `inspect(r)` taking `&T` | P on `*r`, shared | none | none |
| `x.push(y)` or `x.push_str(y)` | D on x, reserved | none | on x at the method |
| Same methods on r | P on `*r`, reserved | none | on `*r` at the method |
| Read-only method | D on x or P on `*r`, shared | none | none |

The [source rule](../src/steps/written/borrowing.rs) reads the
ordered adjustments, including the built-in dereference, target
types and `AllowTwoPhase`. The [instruction rule](../src/steps/lowered/borrowing.rs)
uses the actual `Ref`, its exact place, reference mutabilities and
resolved call with instantiated inputs and output. Borrowing through
a mutable pointer has a borrow-set entry even when the new reference
is immutable. The older reborrow through a shared pointer still
requires a region edge and still has no such entry.

For every tracked issue compare the reserve location, assigned and
borrowed places, kind, issuing region, index and middle point with
the borrow set and `loan_issued_at`. For a reborrow require the
constraint from the supplying local's region to this precise
reborrow region **at that instruction**. An edge elsewhere in the
graph cannot date it. [Activation](../src/steps/replay/loans/activation.rs)
must agree in three ways. Start at the actual operand local at this
argument position. Its last issuing loan, if reserved, has to name
this call location as its activation. Check every borrow's activation
state and the complete inverse map from locations to loan indices.
Several operands of [two](16/change.rs) activate together. Testing
only that there is an activation at the call would lose one.

## C · Who keeps the loan?

**At a break, every new public issue in force has a saved argument
waiting for a particular call.** Consider any new operand. Its
first issue requires an initialized place. In the sole forwarding
case the temporary pointer a has just one consumer, the reborrow
on `*a`. There is no gap, close or drop between these operations.
Its storage lasts past the call. Otherwise the issuing instruction
already supplies the saved operand. A use by the terminator requires
the saved pointer back to its definition. A reborrow additionally
requires its supplier's region for this entire demand. Thus the
waiting operand keeps **both** issues when there are two. A private
reservation can never delay the restriction on x.

For the converse, distinguish the saved operand from the formal
lifetime it supplies. Each saved operand has its own leaf and one
edge to its formal at the call. In a program signature with a mutable
input, each reference input has a fresh formal of its own. Apply the
[shared argument lemma](11-calls.md) to the outer lifetime of
`&mut T`. Invariance of T adds no lifetime obligation since T is
ground.

For an entirely shared signature, [tied(r, r)](40/tied_inputs.rs)
uses two reborrows of a mutable parameter. They have distinct leaves
but feed **one** formal. Follow an issue from either leaf into the
[checked call constraints](../src/steps/replay/loans/calls.rs).
Bounds and equalities can propagate it among private variables of
the application. No edge returns from a formal to an operand. There
is no reference result, and the loan check excludes any local issue
reaching a universal, including static. Thus no later consumer can
require this issue through the formal.

In either case the saved operand and its private base have no later
use. Storage of the parameter or owner cannot end within this borrow.
No primary write kills a live loan here. The first transition after
the terminator therefore removes these issues. For a saved **copy**,
its supplier can still have another use.

[Replay](../src/steps/replay/loans.rs) keeps the entire sequence of
issuing indices per carrier. Propagate issuing indices through the
strongly connected components of the full outlives graph. Require set
equality at each carrier and no local loan reaching a universal
region. The product of issue count and component count is limited
to 1,200,000 before this propagation. The [size reader](../src/steps/audit/listing/cost.rs)
reconstructs this dimension from the compiler's borrow table and
graph along with the other limits of [publication](15-checks.md).
Separately, reconstruct
definitions and all actual uses, including inspections, scratch and
[formatting](12-formatting.md). At each instruction the union of
the sequences for live carriers and the private formatting demands
must equal rustc's complete `Borrows` set before the primary effect.
After it, require exactly that set plus any generation. Check both
cuts even where the public restriction has not changed.

Bracket an insertion by its two neighboring effects and the storage
ends of its surrounding blocks. If it follows a saved operand
before its call, start no earlier than the definition of the final
argument temporary. The source evaluation order and the complete
inventory of uses justify this lower bound. Check constant carrier
membership across the remaining interval. Count every waiting
operand separately, even when several name one function. On the
common fragment this reduces to [the old test](10-shared.md)
with its named, hidden and saved holders.

## B · Which edits work?

At a statement break use a fresh independent expression of the
right type for replacement, available for the entire required
lifetime. Each question inserts one statement in isolation. Apply
the preceding scope, visibility, initialization, mutability and
future-demand tests. A read here asks for shared access, a take
for transfer by value. On a mutable pointer ask separately for
`&*r` and `&mut *r`. The second tests permission to write through r.

| Restriction at the inserted statement | Shared access | Exclusive access or move | Replace a mutable binding |
|---|---|---|---|
| Shared issue or reservation on x | yes | no | no |
| Active mutable issue on x | no | no | no |
| Shared issue or reservation on `*r` | yes | no | yes |
| Active mutable issue on `*r` | no | no | yes |

These are restrictions contributed by the indicated loan. A Copy
read is shared access. For a pointer the two through questions
follow the first two answer columns, independently of whether
the pointer binding is `mut`. An unrestricted fixed r can still
supply `&mut *r`.

To derive the table, insert the fresh read before activation.
Its temporary shared loan ends there. A reservation accepts that
read. An active mutable borrow conflicts already on the prefix.
An exclusive borrow or move is a conflicting deep access in either
phase. A deep access to the pointer conflicts with a loan of its
deref. A shallow write to the pointer stops at the dereference.
In `through` on the reservations page, replacing r cannot redirect
the address already saved by `suffix`. Conversely the edit assigning
to the direct owner hits the borrowed place itself. With a disjoint
replacement, no alias edge into the old loans is introduced. For
a take also check the next use before any store, including a later
reborrow. As before an added move may suppress a final drop.

The [whole formatter](15-printing.md) can itself supply the
element for a push. In `snapshot`, the reservation on line 46
coexists with the loan held by `view`. Using the captured address
on line 47 needs both that loan and a shorter one of the slot.
Both shared demands are over before push needs exclusive access.
Only the owned String is forwarded. On line 50 the tuple instead
holds an address of `words` itself. This issue too ends at the
inner return. The reservation must survive both the formatting
instructions and that return.

**Extending an old shared reference can cross activation.** Follow
the issue of `old` in `prepare`. An extra read before activation
adds shared demand only up to this read. After activation, backward
propagation now reaches a conflicting exclusive access. Search for
the first obstacle since the issue, adding an immediate mutable
borrow at its reserve point and a two-phase one at its call.
Ordinary moves, writes and closes retain their previous rules.
A later shared loan of that very installation starts a fresh search.
This is a counterfactual use of a pointer still in storage. It
does not require its original loan to have survived the conflict.

The written walk predicts the obstruction from these cases.
[Replay](29-conflicts.md) fixes a borrow index from the actual
supplier and asks which instruction first invalidates it, using
rustc's input relation even beyond the current last use. At a
reservation against a shared borrow it must find a later activation
in that relation. It can then pass the reservation and continue
at the next point. The explanation has to fit the first remaining
point. Thus forgetting a kind of use in both walks cannot let
replay silently choose a later one.

## D1 · Why do the readers agree?

Induct on evaluation including the operand prefix of each call.
A name supplies the same binding and receipt in both walks.
A written mutable address supplies one immediate issue followed
by the builtin adjustment in the table. A parameter adjustment
borrows its referent. Only the private reborrow can forward a
supplier without a second public issue here. Its exact kind and
cut remain in the history. A method evaluates its receiver before
its other operands. Each later argument extends the prefix with
its own effects and leaves the saved operands untouched. At the
terminator the distinct operand positions and activation inventory
give the unique waiting set. On successful return, record completion
before result delivery. Both belong to the same compiler edge. This
allows a unit tail to deliver at its closing brace while the loan
ended at the call. The initialization argument supplies unchanged
slot receipts across completion.

In [these unit tails](16/unit_tails.rs) the type and the enclosing
block determine the wait. In `argument` the borrow ends on line 13
when `push` completes. The block supplies the unit to `done` on
line 14. A method and a free call have the same rule. In `result`
the semicolon discards the unit within the block. Its implicit
unit is likewise delivered when the block ends.

For silent calculation inputs the source counts completed mutating
calls as changes of the direct owner. Replay instead walks back from
each marked delivery to its numerical inputs and checks for any such
completion between read and delivery, as well as a change of receipt.
All mutable pointers entering the function have external referents.
No local owner can be affected through one of them. The guard
therefore covers every possible local change in this fragment.
This is why `x + bump(&mut x)` is outside even with an empty
implementation of `bump`.

## D2, E and F · Reading the marks

A dashed arrow is thin for a shared loan and thick for a mutable
one. A separate mutable return has the same width. If the last
operand event is its own issue on the return row, with no intervening
gap or block close, one arrow can say “until it returns”. Constants
without an event do not change a permission. Otherwise the reservation
and its activation receive separate marks, even on one row. The first
names the reserved place. The arrow back names the call that obtains
exclusive use and dates its end. An immediate borrow excludes reads
from the start. The private reservation of `*a` has no column or
second public arrow. It changes no permission of a named place.
The earlier [immutable grouping rule](11-calls.md) still applies.

On an [answered interval](delivery-proof.md) a double line permits
shared access. Short dashes on a borrowed owner exclude a read.
Consider the three dots for values on line 4 of
[reservations](16/reservations.rs). The two double joins between
them are faded. Neither is an insertion answer. Name the holder
and the last end among the distinct live issues. Keep all the contributing
argument links even when naming one call once. A hidden declaration
keeps its own identity. An end date concerns that particular reason.
A restriction from a different loan can survive. A pointer's heading
has no program point. It can say that an immutable binding cannot
be reassigned and explain what `mut` in `&mut` means. Only the
answer at a specific gap grants a read or write there. A first loss
refers to the
immediate address or the activating call, together with its original
issue. For an activation, select the reservation by both call and
place. If the path or argument that supplied the address is on an
earlier row, name the call and say when its arguments were ready.
The date remains that of the closing parenthesis. A call that only
borrows an owner has no installation or destruction mark on it.

“Until push begins” describes access to the variable v when the
reservation is on v itself. A further immutable borrow must end
before activation. This remains true after a fresh reader has
been added, since two immutable loans are compatible and neither
can survive activation.

When the reservation is on `*r` the same restriction holds on
that place, but listing just the uses of the referent would
undercount the uses of r. In `through`, at either break in the
block, try `let _ = &r;` as well as `let _ = &*r;`. The first
takes the address of the pointer itself. It needs no dereference.
A replacement of sufficient lifetime for a mutable r still
works. The original address remains saved. Since r in this
example is an incoming mutable reference, an ordinary fresh
local would be too short-lived. The [offer](19-answers.md)
is left out. Compare `incoming` and `local` in
[one_statement](19/one_statement.rs). A hidden name gets the
shadowing explanation in place of an offer to use it.

### Checking an answer from the events

The [reader of permissions](../src/steps/audit/contract/basis/permissions.rs)
takes the breaks, slots and outstanding demands reconstructed
[from the typed program and the operations](19-answers.md).
It checks all six answers, including the two for access through
a mutable reference. No proposed answer supplies a premise.

Induct on the event prefix ending at the break. A declaration
without a value starts empty. Only entry and installation give
the slot a receipt, and only moving out consumes it. Destruction
for replacement has no intervening break. The last in-scope
declaration of each compiler name therefore selects a slot whose
occupant we know. Test whether the first loss of that receipt
is already past. For a close this amounts to absence of the
lender from the active slots, since it was present at issue.
For a conflict compare its event with the cut.

Collect every loan already issued whose end still lies ahead.
Each must name the current receipt of its lender. Apply the table
in B to this set. In particular the shallow replacement test
looks for **any** direct loan, even an immutable one. A visible
mutable binding with only loans of `*r` passes this test even if
none of the deep accesses works. A fixed binding admits a first
installation exactly if it stays empty up to exit, since a move
leaves the slot moved. For a move, index the last use of each
receipt, omitting conditional destruction. No use of that receipt
can follow a new installation. Thus this index tests the entire
suffix without searching it at each break. A value already saved
as a call operand has its own outstanding loans.

Compare the state, visibility, loss and each edit answer. Derive
the required stroke and the offer of reassignment from the same
calculation. The last-use index has at most one entry per event.
Looking up a receipt uses the prefix of the slot's installations
and moves. Testing each holder's interval at each break is
bounded by the grid and ancestry charges of [17](17-reborrows.md).

The [page reader](../src/steps/audit/contract.rs) reconstructs these
obligations from the compiler history, including both incident
indices for a joined mark. Independently enumerate the primitive
types whose forwarded or unused call results may be silent. A
reference result cannot pass this exception, even if two earlier
walks were to forget its consumer. The reader checks widths,
directions, participants, words, source links and ordering. The
[placement argument](4-page.md) reserves room for at least three
dashes on a call shaft. A separated end gets a fresh track when it
would collide. Counting only a return date, or only an arrow style,
would lose the connection to a particular loan.

The [excerpt rule](15-excerpts.md) includes this whole set of
incidences. A reborrow through a parameter touches its column, which
must remain. A direct mutable argument touches both the owner and
the call. If an earlier holder has lost permission, its reason names
this issue or activation, joining its column to the same group.
These incidences persist even when a later action removes every
gap naming that holder. Contract and drawing retain the original
order of issues, activations and ends.

[Tests](exclusive.rs) probe the edits with rustc on the unchanged
suffix. Separate tests remove a private issue, shift the reborrow
edge, alter both result inventories or change the delivered dashes
and dates. Flipping any one of the six answers in both readings
of line 38 of `through` must also stop publication, including
answers which do not alter the line. These are finite challenges
to the argument.

### Before a call has finished

Extend the [argument about settled lines](delivery-proof.md).
Consider the whole binding, even when it holds a reference. An
immediate mutable address removes both kinds of access at its
operand. A reservation removes only exclusive access there. Each
input is evaluated before the next. No admissible access or
insertion comes between activation at the call terminator and
return on the single normal path. The end of the reservation and
the loss of any older shared reference across activation can
therefore have one date. It is the closing parenthesis of the
[argument list](11-calls.md), even inside grouping. The delivery
of a unit result can have a later date.

In [reserved](16/last_input.rs) try `&old` and `&mut pages`
while supplying the number, then again just inside the outer `)`.
First only `&old` works. Then only `&mut pages` works. In
`immediate` even `&book` fails while supplying the number.
In `through` the reservation is on `*r`. It permits `&r` but
blocks `&mut r`. In `at_brace` the borrow and the activation
are already past above line 36, before the unit reaches `delivered`.
The old exception for a loan ending at inspection or a write
still concerns shared loans here. All new mutable addresses
supply a call.
