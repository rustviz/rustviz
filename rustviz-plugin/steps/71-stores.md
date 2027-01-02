# 71 · Replacing a field and filling a hole

In [birthday](71/birthday.rs), `r` borrows `user.name`.
The double line at `user` rules out borrowing the whole mutably.
The thick line at `user.age` permits changing the age. The use
of `r` below the change still works.

Two [assignments](71/mail.rs) can have the same text.
At the first, `user.email` still contains a String. At the
second, a move has left it empty. Which dot needs a triangle?
Now try moving the **whole** before the assignment. An empty
field can be filled. A missing owner cannot supply a field.

## The new place on the left

Admit the immediate, named fields of [61](61-places.md) as the
destinations of ordinary assignment and of the built-in scalar
compound assignments already admitted for variables. The
receiver is an owned mutable binding. An adjustment, access
through a pointer, another selector or an overloaded update
still needs its own rule. An assignment is neither an address of
the whole nor a mutable borrow of a field. It contributes no
loan, arrow of borrowing or alteration to a disjoint grant.

Retain the owner and selector tokens **at the destination**.
They are distinct from the tokens for any use of that field on
the right. A compound assignment has one written destination
and two obligations at it. In `p.n += p.n` there are two written
selections, two reads and one installation.

## A · Which value leaves?

Keep the [installation of the owner](61-places.md) and one
receipt at each full child. Installing the whole supplies all
children. A field installation supplies that child alone. These
children may now have different suppliers. An instruction that
uses the whole still needs them all, even if the most recent
whole installation is still present. In particular tracking
only the last statement that filled the root would conflate
two versions of an untouched sibling.

Evaluate the right side, saving each operand as in
[construction](13-wholes.md). A built-in compound assignment
then reads its destination and calculates the result. A plain
assignment requires **presence of the owner**, never fullness.
The old value at the destination is the one present at this
point. Thus `p.name = p.name` moves out the very value it is
about to put back. A right side can even replace `p` before
the field receives its result. Inspecting the state before the
right side would charge the wrong old value in both cases.

If the old field is full and needs destruction, destroy that
receipt before the new one arrives. This is one occasion. A hole
and a value without glue both owe none. Preserve the earlier
distinction for tuples. Their already saved operands can form
the tuple in the installing instruction itself. Install the new
receipt, preserve all disjoint receipts and holes, and test
fullness from the resulting family. At whole replacement or
close, apply the ordered list rule to **these** receipts.

For the instruction account demand the actual destination local,
projection index and projected type. Match the initialization of
that path, including on the success edge of a call. A tracking
bit says which place is present. It cannot name the supplier.
Follow the operand into the installation as well. A drop of
a field inserted by elaboration at the brace and an old field
being dropped at an assignment can have the same MIR place.
Retain the original candidate and its identity across elaboration.
In one case the projection pays one part of a whole occasion.
In the other it pays exactly one earlier field receipt at the
write. Check each normal continuation.

An initialization index and a receipt have different lifetimes.
On the straight path the latest initialization of a child remains
a witness in `EverInitializedPlaces` even after reassignment of
its parent. On `StorageDead` rustc removes the initialization
indices of the local itself. An earlier index on a projection
cannot establish presence, either before or after this point.
Compare the current uninitialized bit on the exact path as well.
For a child without its own path use its parent's bit. Require
an actual path for every separate move and every store.

## B · One new move

Send the new hole forward as in [61](61-places.md). A field
write becomes the first obstruction to taking the **whole**,
since it would require a present ancestor. For a take of that
same field the write is a repair, provided none of the intervening
operations needs that field. For a sibling it is neither. Only
the repair can make a later use of the whole possible after the
extra take. It can remove an old triangle as well. Requiring the
unaltered list of future drops would wrongly refuse that edit.

In `p.n += rhs` the read belongs after `rhs`. In particular if
`rhs` first installs another whole, test the new `p.n`. Check
the same order even when rustc saves several temporaries, checks
overflow or combines the read and installation into one point.

## C · Can the earlier reference be used again?

A grant on `p.email` is affected by replacement of `p.email` or
`p`. A grant on `p` is affected by either too. A grant on
`p.name` is affected only by an overlapping operation. At each
grant on a path take the first such conflict, which can already
be inside the right side. The write is a conflict even in the
absence of glue. When there is an earlier replacing drop, it is
already a write at its own instruction point. A new receipt,
however equal the value, cannot revive a lost grant.

## D · Two ends of a transfer

Account for every destination independently of the right operand.
Read the two written selections back in order from the typed body.
If one is implicit in an update, require that read and its matching
field installation around the checked operation. At publication
reconstruct each child's receipts and consumers by following its
own declaration position. Recompute which subsets owe a drop and
the barriers to edits both at the whole and below it.

A phrase naming a source needs the source receipt and its
occurrence. A phrase naming a destination needs that installation
and its occurrence. A statement about the old value needs its
receipt immediately before replacement. A statement about filling
the last hole needs all children present afterwards. The permission
to make an edit is still a fact at a break, independent of these
statements about operations.

**One transfer, two different sets of fields.** A move out
normally names the children left in its source. In `from_sibling`
both ends are on the same User. The old name survives the take
of the email but is destroyed at the other end of this very
arrow. The two dots have the same height. Stating that the name
stays would let a reader attribute the old value to the result.

When a moved field supplies a field of the same binding directly,
state the balance **after** the assignment, once at the receiving
dot. Link both selectors. The target is present. If the transfer
repairs the last hole this gives “all its fields again”. Otherwise
“only …” enumerates exactly the children then full, in declaration
order. In `one_at_a_time` these are first the name, then the
email. The source walk follows the destination of the take. The
page reader starts with the installation and works back through
its direct operand. Both intermediate and final sets of receipts
must agree. Only the final one can justify these words. A use
inside an argument, as in `twice`, still has its own date and
balance before the call.

These are the additions to the [table of claims](19-answers.md).
Keep the subject of the invalidated grant separate from that of
the action invalidating it.

| Words | Required answer | Page check |
|---|---|---|
| `p.x` receives a value | One installation at this position with this exact input | Selection, consumer, mode, type and both written tokens |
| “The String that `p.x` owned” | A full String immediately before this replacement | Singleton list of portions at the earlier destruction, including its receipt |
| “`p.x` was reassigned” or “was updated” | The first incompatible action on the chain touches this position | The action, original issue, loss date and links to this selector |
| “only …” after an assignment | The direct move and installation have the same parent and a proper nonempty subset survives | `Remaining` at the installation, covering both selections |
| “all its fields again” | This position was missing and every position is full immediately after installation | The previous child state and the complete ordered balance at the installation |

## E and F · One decision per owner

The [opening rule](61-places.md) is unchanged. A field written
on the left counts as used. Draw a transfer with the correct
column at **each** end. Use the name by a mark wherever one line
serves several places. The receiver carries a triangle exactly
for the old destruction, including at a field assignment. No
sibling acquires or loses a value at that mark. For the whole
the change is in fullness, even where no mark is on that line.
Check the resulting intervals against all applicable loans.

At [columns](71/destinations.rs) both ends need names. Anchor
each name on its own side with the ink of its own column. This
makes the assignment readable in either direction. The two
positions of `single` share one column. A loop has no second
side. Give it one caption in transfer order, contracting equal
names to one. A group with separate lines needs no such label
at that end. These decisions apply to the two ends independently.

For a straight transfer between columns allow each labelled
side 26 pixels plus 14 per unit of display width. Start the text
11 pixels from the sending axis and 21 from the receiving axis
to clear the head. With both labels the sum of the two clearances
is 32, leaving at least 20 pixels between the text boxes. The
[page reader](../src/steps/audit/tracks.rs) instead reads the
two anchors, baseline and direction from the marks, reconstructs
the boxes under the same font bound and requires at least four
pixels between them. It checks clearance even at intervening
columns. For a loop put the end of the caption eight pixels
beyond the bend. Check its full extent as part of the route. A
dot alone takes the label on the left at its own height. As for
the headings, the font bound is a premise about the host.

## A calculation while a different field changes

In [pending](71/versions.rs) the first input is `p.number`. It
still denotes the same value when the addition receives its second
input. The assignment in between reaches `p.title` and the whole,
leaving the first input untouched. Keep a revision per address for
the [delivery test](9-operators.md). Advance every revision on
replacement of the whole or a grant of mutable access to it.
Advance just the two overlapping revisions at a field write.
Conversely `stale` writes to the very field providing the first
input and is outside. In the instruction account check the
receipt immediately before delivery and rule out intervening
opaque access separately.

In `send`, the grant to `r` names the new title, although the
receiver reservation is on the original owner. To say who can
still read while the receiver waits, require the receipt at the
grant's own address when the receiver is evaluated. At activation
the overlapping owner suffices. A call through a mutable receiver
can change every field. So can replacement through a mutable
pointer as in `erase`. Both leave the caller's receipts in place.
On later reads and destruction check the last possible change to
the contents at every affected address in addition to the receipt.
