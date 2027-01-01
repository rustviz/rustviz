# The two times in a replacement

Read the receipt in [close](29/a_column_for_the_result.rs)
and the one in [through](36/which_write.rs). In the first a
choice supplies the new String. In the second a call supplies
it and the write goes through a pointer. The text on each
receipt gives the old destruction before the installation.
In `close` the place can already be empty. Only that receipt
can need “If s still owns a String”.

## Rule

Keep the domain, histories and drawings of [36](36-with-19.md).
Use the order of [29](29-receipts.md) also in the one assertion
that covers a construction delivered to an occupied name,
or a delivery through a pointer. When the destination owes a
drop, give the destruction and then say which value arrives.
Name the call that returned the result. Give the owner's name
if it is on the page. An input pointer can designate a place that
has no such name. In [outside](18/through.rs) the old value
belongs to what `r` points to.

## What changes in D–F?

Write `i` for the supplying event, `d` for the destruction and
`j` for the installation. A–C give `i < j` and `d < j`. They
give no uniform order of `i` and `d`. In [tuple](14/replace_whole.rs)
the tuple is assembled after the old value drops. In `record`
the constructor has returned before the drop. In `reset` in
[filling](18/filling.rs) the call has already had access to
the destination by the time the old String drops. In `replace`
in [through](18/through.rs) the move out of `y` precedes the
destruction.

The word “Then” orders **d and j**. The phrase “the value
from y” identifies the operand of j. It imposes no later read
of `y`. Likewise “the result of give” identifies an operand
already returned by the call. The diamond number identifies
the assembly irrespective of its position relative to d.
The corresponding arrow accounts for the transfer of this
operand to the destination. Its incoming end with the triangle
pays for d. In particular the two ends of one arrow can repeat
the assertion without claiming two destructions. On a diamond
only the first item makes this claim. The next item names the
type and possibly the variant of that very construction. It
adds no event.

The [writer](../src/steps/words.rs) puts the destruction first
when the named delivery has the replacing form or the checked
pointee type requires a drop. By the existing construction and
pointer arguments the former has the old receipt and the latter
is a reference to a whole initialized place. The
[reader](../src/steps/audit/speech.rs) starts with the independent
[obligations](../src/steps/audit/contract.rs). It consumes the
destruction, including the name where present, before accepting
the transfer. Without a replacing drop there is no such prefix.
Check the delivery, its links and its destination as before.

For the type of a call result follow the arrow to the star.
Its column heading gives `&mut T`. There is exactly one
built-in dereference and no conversion at this store. The
result type is T, also when the owner is outside this function.
The [contents check](../src/steps/audit/contract/indirect.rs)
requires the type supplied to this particular store to equal T,
including the identities of any definitions. A second result
with the same mode of transfer and the same destruction
obligation cannot substitute. The heading remains required
with any visible arrow by [15](15-excerpts.md).

Thus the receipt and its endpoints entail exactly the same two
facts, with the same witness of order. A bare move of a Ticket in
[ticket](18/through.rs) has no such first fact. A conditional
destruction in a choice still has its own item. Neither the
classification of a dot nor its incidence with an arrow has
changed. This gives the same coverage and inverse as in 36
under the preceding size and display assumptions.
