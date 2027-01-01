# If I lend it again, who has to wait?

Consider three uses of the very same identifier.

```rust
let r = &mut s;
let q = r;                // takes the reference
```

```rust
let r = &mut s;
let q: &mut String = r;   // borrows through the reference
```

```rust
let r = &mut s;
let q: &String = r;       // lends for reading
```

In each case q keeps s exclusively borrowed until its last use.
In the first case r has lost its value. In the next two r keeps
its value. Only in the last case can we read through r while q
is still needed. The syntax of the right side would settle none
of this. Try [handoff](17/handoff.rs) and [keepers](17/keepers.rs).

## Which programs?

Extend [16](16-exclusive.md). A local with type `&mut T` can
be filled once, immediately or later. T ranges over the previous
ground types. Count entry and each installation in the whole
function, independently for each declaration. A move leaves an
empty slot and preserves the count. Retain the previous rule
for shared references, and keep reference results outside.

Admit these sources of reference values.

* The name of a pointer, either by value or adjusted by a built-in
  dereference and a borrow of the same T. Check the kind and phase
  on the actual adjustment.
* `&mut x` on a ground slot, `&*r` and `&mut *r` for a mutable
  reference r. A written address can in turn undergo the above
  adjustment. As in 16, addresses must supply a name or a call.
* A bare reference as a value statement. In particular `r;` for
  r of mutable reference type moves r and discards that value.

The new cases use a single place or address. Blocks in surrounding
expressions, including other arguments, still give their usual
statement breaks. A block that itself supplies a mutable reference,
an ordinary reference to a reference, formatting a mutable pointer
and an arbitrary access through `*r` need separate rules.
The earlier signature, operation, source and size conditions apply.

## A · Which value travels?

Give a full slot a receipt for its installation. Each reference
receipt has a supplier. Record an input declaration or literal, or
the particular occurrence of a borrow. Copy carries this identity
to a second receipt leaving the first available. Move empties the
source. A new address is a fresh value. If it addresses `*r`, attach
the supplier of r to the new issue. This produces a finite chain
back to an input or a direct loan. Follow it even after a move or
the close of an intermediate slot. A reference can keep denoting
the same place through changes to its contents.

Induction on evaluation gives uniqueness. A name selects one
visible declaration with one reaching receipt. A direct borrow
uses the actual current receipt of its ground place. An adjusted
name supplies its place before any value transfer, so borrowing
through r does not spend r. A written `&mut *r` already produces
an address. Any further dereference and borrow acts on a temporary
containing that address. Each such temporary has just one supplier
and is consumed once. A link to a parent always goes to an earlier
issue. A shared input or copy cannot acquire permission to write.
A ground result cannot pass a reference back to its caller. Together
these cases close the induction for slots, arguments and discards.

In particular `let view: &i32 = &mut x;` first borrows x **mutably**.
It then borrows through a private mutable pointer to provide a
shared reference. The two permissions concern different places.
The stated borrow of x is exclusive throughout its duration. The
use of view is shared. In `let view: &i32 = r;` with `r: &mut i32`
the new loan of `*r` itself is shared.

## C · When does each restriction end?

For an issue i let P(i) consist of i followed by its earlier
suppliers, omitting inputs and literals. At a statement break,
collect a witness for every future-used reference receipt already
in a named slot, including hidden ones, and for each argument
already waiting for its call. Give every issue on its path that
witness. An address of a shared pointer for formatting has two
obligations, its own slot and the value stored there. Keep the
full path of the latter. Distinct arguments remain distinct even
when they have the same supplier. A reference used to form a child
need not itself be used again.

**Claim.** At such a break an issue on a named place restricts
that place exactly when it has at least one of these witnesses
and storage of its base has not ended. Removing a restriction on
`*r` at the death of r removes just that restriction from each
path. Keep walking past it.

Here is the argument at instruction granularity. Seed demand at
each actual use of a carrier, including a let inspection. In the
single-definition fragment it runs backwards without a hole to
its definition. A move or shared copy requires the source region
to include the destination's demand. A reborrow adds an outlives
edge from the base region to the new region, and the assignment
links the new region to the actual destination. Therefore demand
at a descendant reaches each ancestor, independently of the
storage of the intermediate pointers. Demand can include earlier
points, even before an issue. Only a generated loan restricts a
place.

For the converse, inspect all seeds and edges that could extend
a local region. Input lifetimes are independent, no output has
one, ground values mention none and each pointer slot has a single
definition. A carrier has no destructor that could need its target.
An ascription constrains the same installation. A fresh call
lifetime for a reference argument reaches that call. No other
holder shares it by a result or an input equality. The closed
format construction has the uses and end proved in [12](12-formatting.md)
and [15](15-printing.md). The only possible additional local
demand therefore comes through another delivery or reborrow of
this carrier. Unwinding destroys ground values without looking
through a reference. This exhausts the backward paths to a use.
Intersect with forward generation and kills. An incompatible
store or access on a needed path would fail borrow checking.
Storage death of a pointer base can kill a loan on its dereference
without such a conflict. This proves the claim, since at a break
all intervening deliveries are complete or saved for a call.

In [surviving](17/surviving.rs), `pen` keeps the issue on s through
the later call. The restriction on `*r` ends at the inner brace.
In `earlier` and `later` the difference is private. The temporary
holding `&mut s` dies at the inner semicolon in the former, and
after the outer call in the latter. The reserved arguments of
[16](16-exclusive.md) keep their activation and end at the call.
The other private reborrows may lose a loan at a different point.
Predict their base storage from the compiler's source scope tree
for the expression in the selected edition. Check the actual
StorageDead and both sides of its effect independently.

## B · Can I use it one more time?

C concerns this program. A gap asks about an edited one. For example
right after `q.push_str("!");` in `lend_again` the child loan has
ended. An additional use of q would still fit. Just after the next
call through r, the very same edit fails. In both places the
original program has finished with q.

Take a full reference receipt and try to extend it up to one new use
at a break g. By C this requires every link on its path, continuously
from issue up to g for as long as that base survives. Test the
intervening operations on the **base of each link**. A reference
through a dead intermediate pointer can still have a live ancestor.

| Intervening access to a base | Obstructs shared | Obstructs mutable |
|---|---|---|
| Copy read, shared borrow, reservation | no | yes |
| Move, assignment, immediate mutable borrow, activation | yes | yes |
| End of a direct owner's storage | yes | yes |
| End of a pointer through which the loan was made | no | no |

A destructive replacement starts at the retained drop. A primitive
compound update reads and writes in one operation at the target,
after its right argument. A shared obligation conflicts with the
write. A mutable one conflicts already on the read. Give the
combined operation a single date. A mere inspection that seeds
liveness need not be a conflicting access.

The table follows from the borrow kinds on overlapping places.
Borrowing through a pointer acts on its referent. It can conflict
with an earlier loan of that same dereference. It does not access
the underlying named owner directly. Conversely a move of the
pointer conflicts with a loan through it. The only possible
coexisting mutable restriction before activation is a reservation
with compatible shared uses. The reservation consumes a saved
argument, so it cannot itself supply a dormant reference. For a
direct owner the end of its storage invalidates any still demanded
local loan. The end of a pointer slot only kills the restriction
on its dereference.

Pick the earliest obstruction on the path. If there is one, the
extension is impossible. The original loan may already have ended
by then. If none exists, extension adds only the demands described
by C. The one-installation rule excludes any path from a reference
back through itself. No conflict already present when each loan
was issued could have prevented that successful issue. Later
activations are in the table. Thus the extended prefix admits
the new short use, subject to the checks **at** g.

Those checks are the [access table of 16](16-exclusive.md#b--which-edits-work),
visibility, fullness and mutability. A future demand on a receipt
forbids taking it away. A new short loan ends before the suffix.
A move with no later need preserves it, with any exit drop adjusted
as before. A replacement uses a fresh independent expression of
sufficient lifetime. Replacing a mutable pointer itself does not
demand its old referent. It is a shallow write, so restrictions
on its dereference can end without redirecting existing children.
Subsequent uses of the slot see only the independent replacement.
The old paths kept by descendants still have their original
suppliers. With no reference result, no other installation in
that slot after its first, and no referents stored inside T, this
change adds no new obligation to the prefix. These arguments
apply to one edit at a time under the standing typing and lowering
conditions. They establish both directions.

In particular the edits assume a type at which the proposed access
makes sense. Before the first assignment to `let q;` the slot
itself is empty. Even asking for `*q` here may fail inference.
In [assigned](17/last_loan.rs), ask first for `&child` above
the assignment. Rustc reports E0381 with or without the type.
For `&*child` it reports E0381 with the type, E0282 without it.
Only the first of those two dereferences tests initialization.
The [edits](page/inside.rs) keep the two failures separate.

After a move, the slot
cannot be read. An attempted use can also extend an old loan
across a conflict. A second error in that edit does not mean
the original program still had the loan.

## D1 · Reading the instructions

Start from local declarations, storage and the actual operand
modes. Derive the holder of each address from its source region,
specific constraint edges, destination, use facts and move data.
For a shared-base reborrow, account for its edge even when
`BorrowSet` has no issue. For a mutable base require the issue
itself, including a private temporary. Compare each named chain
against the public issues encountered in the concrete derivation.
Each receiving move of a mutable reference must spend the very
receipt used by its source. The reaching-definition and assignment
checks apply to the entire instruction sequence.

Before every primary effect, take the union of those trails at
live uses and along their intervening carrier intervals, stopping
each individual restriction at the storage death obtained from
the instructions. Add private formatting obligations. Compare
the complete set with rustc's `Borrows`. Then check generation
and kills against the set after that same effect. Date an early
exit of an issue by the final witnessed use in the preceding
instruction. Date a primary kill by the very storage instruction
and match it to the predicted close. The two sides of one
instruction are distinct in this comparison. At a break require
each participating carrier and each relevant base to agree
throughout the interval allowed for the insertion. Compare
witnesses individually, including the argument and call indices.

For each call and compiler loan index, record the last operand
among the actual inputs whose trails contain that index. Include
the receiver and, for each formatting address, the trail of the
pointer it reads. Operand event order is evaluation order. Thus an
induction over successive inputs maintains the maximum event number
for each index, even when an earlier input supplies the same address.
Use this index to explain an end at call completion. It is obtained
without traversing the source reader’s parent links or its table of
pending arguments.

A break after a tail of type `()` requires a semicolon. In the
unedited code MIR may already have delivered this unit before
the tail's temporary storage ends. First put the break on the
required side of **each** storage end. Only delivery of that
unit to a return place or a binding still being introduced may
then fall on the earlier side. The edit supplies a fresh unit
after the inserted statement. Record every unit tail at the
immediately enclosing inner brace. If a call supplies it, date
completion and loan ends at the call, and the outward delivery
at that brace. In [nested](17/breaks.rs) the method on s has
therefore finished when push is still waiting. There is no
reference in either
unit and the edit has no access to the destination. Bound the
break by the next instruction with a public effect. For
`let answer = { q = &mut s }` this matters even though q,
carrying an obligation on s, can still be used.

Compute possible extensions separately. The written walk keeps
as yet unobstructed issues at each named place. Each operation
discharges the affected kinds in event order according to B.
Compare the identity of the obstructed issue, the first operation
and the answer at the break. Here is why replay can determine these
without trusting the source walk's list of operations.

### The first conflict on a trail

Extend the [restriction lemma for shared owners](29-conflicts.md).
Fix the ordinary instruction path and a reference in a named slot.
Take every index on its compiler trail, even a private reborrow,
and the first applicable `loan_invalidated_at` point strictly after
that index's issue. Compare positions along the path. The order in
the table, the index number and the last use of the reference
are immaterial. For a shared issue pass a pure reservation
under the conditions of the lemma. **Never pass a reservation
against an active mutable issue.**

**Claim.** For any prefix ending at a break in this slot's scope,
an access in the prefix obstructs extending a particular link if
and only if the search for that index has reached an applicable
conflict. This includes the end of a direct owner's storage. An
intermediate pointer can go out of scope without such a conflict.

**Proof.** Use the two checks in `rustc_borrowck/src/lib.rs` and
`polonius/legacy/loan_invalidations.rs` on the pin. For a bit that
the extension would require at entry, the path-overlap test is
the same. Each named supplier is either shared or immediately
mutable. No pending receiver supplies such a receipt. For
`BorrowKind::Mut` here, `path_utils::is_active` therefore returns
true. Both checks reject an overlapping copy, shared address,
move, store, competing reservation or activation. A
`FakeRead` can contribute to the need for a loan without being
an access of this kind. For a shared link use the earlier
column, including the one correction for a reservation. The
reservation must take the very same place into an unnamed
temporary and its activation must also invalidate that index.
Search the intervening points as well.

There are just two place shapes. For x the search has at least
the return point, since `path_utils::borrow_of_local_data` holds.
It can reach a drop or end of storage sooner. For `*r` the
projection is exactly one built-in dereference of a mutable
pointer. By `places_conflict.rs` a deep access to r can overlap
`*r`. A shallow `StorageDead(r)` cannot. Nor does the return rule
supply a point for this indirect loan. Consequently an empty
suffix of the table is possible in this case. This explains
[external](17/surviving.rs), where q can be used beyond the end
of r. An unnamed intermediate base is consumed by the adjustment.
It has no subsequent access to the referent through that base.
Check this too by requiring no later invalidation for its index.
The links earlier on the trail are still tested individually.
This proves the claim for each link.

At the selected point require an explanation in the replayed
instruction. Even a correct location can leave two possible
explanations. In [add_tax](17/updates.rs), the same instruction
copies price and assigns to it. The old mutable loan conflicts with
both accesses. In `see_price` only the assignment conflicts. Giving
the assignment in both cases would reproduce the position and all
access decisions while losing the earliest cause.

Use the compiler's **input vector**, before any conversion to a
relation. On the pin `emit_loan_invalidated_at` appends one entry
per conflicting access to an index. The statement visitor consumes
the right side and then mutates the destination. Neither the issue
code nor the export merges equal entries. Count the entries at
the first point. Independently recover its accesses from the traced
operands and destination. Match the count and take the first in
operand order. A storage end, a return and a pure reservation
supply one entry each for an affected loan. For a move back into
the same slot the move precedes the installation. No activation
and conflicting argument of this class can coincide. The arguments
for a reserved receiver are already in distinct temporaries.

In [change](17/obstacles.rs) with checks on, the point is the read
of x while computing the pair. In `per_day` it is the test of
the dividend. A direct operation can instead have the two accesses
at one point as above. Use the [first access](9-operators.md#which-instructions)
for each update. Check delivery to the same target before dating
the combined operation at its store. For a shared address the
first conflict is the store. No insertion can separate the read
from its store. In `double` the earlier explicit use of count on
the right wins even over the implicit read.

Finally [restrict to the holder](../src/steps/replay/loans/conflicts.rs).
Its receipt must remain in the slot. A direct close matters only
for a holder with a later close. Check the order of the actual
storage ends. For an ordinary conflict require agreement on which
side of the holder's close it lies, using both compiler storage
and the event cut. Minimize over all remaining links by instruction,
then by event within it. This last comparison uses operand order,
including consumption before the receiving store. The path
criterion of B now gives the first obstruction for the holder.
In [before](17/obstacles.rs) the read of x obstructs q at its
ancestor, although the loan of `*r` has no such conflict.

The [checks beside the search](../src/steps/replay/loans/invalidations.rs)
reverse the table and take away individual points without changing
a single instruction. Taking away a reservation in `waiting` leaves
the activation. Taking away the read in `change` leaves the store.
Adding a point at the shallow end in `external` must stop replay.
Doubling the entry for `see_price` or removing one of the two for
`add_tax` leaves the point and index unchanged. Both fail.
These checks distinguish origins of an answer. The proof assumes
the compiler's complete access relation for the stated language.

## D2, E and F · What can I read back?

The solid arrow from r in `move_pointer` spends r. The thick
dashed arrow from r in `lend_again` lends through r. These
observations include implicit loans. A weaker result states both
permissions. An end uses the width of the original borrow. It
joins the place whose restriction ends to the last holder or
call. All restrictions ended by a pointer's storage death share its
one closing dot. The next sentence names the still borrowed
place and any already installed keepers with a later written
use. A run of simultaneous ends records its first index and
length. Link every issue in that run. An external input has
no local owner's name. An implicit inspection or a pending
argument alone gives no evidence of a later use by name.
No arrow returns a reference value. After a final
move even a coincident end cannot restore the spent slot.

Two separate ends after one operation have one date. Within
that date show a loan before the loan it depends on. A borrow
of the slot for printing also depends on the loan of the value
behind the pointer. Each issue has at most one such parent,
strictly earlier. Visit the trees in issue order, children in
issue order, emitting a parent after its children. Filter this
order to the ends due. Keep intermediate nodes even when their
own restrictions have already ended. Thus in
[append](19/call_ends.rs) the last use of `*r` by `push` comes
before the release of v. In `across` the ends on p and x
are ordered even though the middle slot has gone.

This affects no question at a break. The history still numbers
ties in issue order. For the page sort by paths from the root,
a proper prefix last. This is the traversal above, since the
first differing issue orders two branches. The reader instead
walks the trees backwards and compares the measured tracks in
the required order. For several ends at one place, only the
last can remove the final obstacle there.

A gap lists the holders, names the restricted place and dates
the last demand for these borrows. The [date](19-answers.md#c--two-dates-for-one-issue)
can be later than the storage death of an intermediate pointer. Hiding changes which declaration the
spelling selects. It leaves the date and its link in the older
column, as in [reserved](17/breaks.rs). Multiple keepers of a single loan are
distinct from multiple loans. In particular a child that only
allows reading can keep a mutable ancestor alive. A line disabled
by an earlier conflict links the actual loan and its obstruction,
even when that loan is an ancestor. A scalar copy inside a
calculation that first disables a reference therefore needs its
own mark. This supplements the [operator rule](9-operators.md).

A loss has two places to account for. The obstructed loan selects
a binding and gives the earlier source link. The conflicting access
determines the subject of the sentence. A move of r acts on its
slot even if an older loan was on `*r`. A reborrow from r acts
on `*r` even if the base is a fixed binding. For activation look up
the reserved operand of the same call on this base. There is only
one, since a second reservation there would conflict with the first.
Its kind of access selects the subject. Its activation dates the
loss. See `view` after line 8 and r after line 44 of
[keepers](17/keepers.rs).

To check the [edit answers](16-exclusive.md#checking-an-answer-from-the-events)
on a chain, include the open issues on each ancestor, each at its
own base. A restriction on `*r` and the one on the local owner can
therefore give different answers. For surviving names, omit an
implicit inspection as a last use. The inspection precedes any
ordinary access to that receipt, so an omitted inspection cannot
hide a later written use.

The [page reader](19-answers.md) recovers the suppliers, parent
links, ends, every break and the exact lists of named and saved
witnesses. It finds the first incompatible access on each chain
even where the histories claim that the reference still works.
Read the participants, permission, dates, affected dots, widths
and endpoints separately. The ordinary track, compression and
hover checks still apply. An additional size bound charges
mutable bases times possible carriers times the greater of rows
and instruction count before following the chains. Recount these
factors independently over MIR declarations and locations when
checking a refusal.

The page reader starts at each argument position and traces its
supply once. It derives the saved head, the extra demand for a
formatting address and the full ancestry from its own paths.
Compare the complete table of operands, then use the list at each
call and issue for gap links and the final release. Even an earlier
operand whose removal would leave the maximum unchanged is owed.
A sentence about surviving loans at a closing brace joins the
entire run of storage ends to the pointer and all those holders.
These are also edges of the [excerpt relation](15-excerpts.md).
In [loan_groups](17/loan_groups.rs) both children of pen stop
restricting it at its closing brace. Both still require the earlier
loan of s for the print. Only the request that includes s can
remove their columns. The two transfers from x into y are unrelated
and stay.

### When the dot and the change lie on different rows

Take the [row rule](delivery-proof.md) with the reservation case of
[16](16-exclusive.md). An exclusive reborrow of `*r` excludes
even `&r` until that reborrow ends. If it ends on installation
or inspection of the child, the interval up to that statement's
end must stay faded on r even when r is fixed. In
[borrowed and assigned](17/last_loan.rs), inserting `&r`
as the next operand after `&mut *r` fails. With `&*r` instead,
a fixed r keeps its double line. Apply the rule to every issue
ending at that event, including ancestors required by a child.

An old pointer can also cease to be usable before or after the
row that tells us why. An argument to formatting is borrowed by
the time the next written argument is evaluated. The dot is on
the invocation's last row. Until then the earlier exclusive
pointer in `print_price` can already be unusable. The sentence
names the written argument on line 26. The dot stays on line 28.
For a capture, cite the name in the format string. This can
precede evaluation. Start fading at the written occurrence in
both cases. The reader counts line starts up to the byte of
the name required in the underline.
Conversely the implicit read of `price` in `add_tax` must wait for the
right side. It can appear high on the page. A loss at this read
gets the same interval as a loss at the store. These are the
only additional cases here. Ordinary reads, moves and borrows
are dated by the occurrence, activation by completion, and
retirement by the actual brace.
