# What does the star copy?

In [a_score](65/a_score.rs), `m` can point to either score.
On line 13, Rust copies what `m` points to into `n`. Try
adding one to either score before that line. Both changes would
be refused. After the copy both changes work, and we can still
print `n`.

## What the signature tells us

**Both borrows must last through the copy.** The [signature
rule](35-constraints.md) finds the two inputs with a lifetime
required by the result. Loading through `m` uses that result.
Both end arrows therefore start at this use of `m`. Their links
go back to different arguments on line 12. The [tests](page/result_copies.rs)
check both links and ask the compiler about both changes, before
and after the copy.

**The signature leaves the choice of input open.** In
[saved_reader](65/saved_reader.rs) the only input is a reference
to a scorecard. The function returns a reference to just one
field. Even one required input is insufficient reason to label
the read as a copy of the input.

## What the pointer tells us

**Each copy of the pointer leads back to the same result.** The
[source account](../src/steps/values/carriers.rs) groups the
bindings of a result by the call that supplied it. Use the first
binding to name the place reached through that result. The
[instruction account](../src/steps/replay/loans.rs) starts with
the result local. The first named destination supplies that same
name. A temporary leaves the name alone, and an assignment of the
pointer passes it on. Each named reference has a single
initialization on this path. Induction over those assignments
gives the same name at every later read. Another call starts its
own account, even if it might return the very same address.

**The first name dates the contents.** In `saved_reader`, line 12
makes the result available as `p`. Line 13 copies the pointer to
`q`. Line 14 reads through `q`, using the contents available
since line 12. The [instruction check](../src/steps/replay/loans/contents.rs)
requires the receipt for `q` at this use. The [page check](../src/steps/audit/contract/basis/contents.rs)
recovers the first binding from the origin of each pointer, then
checks which contents reach the read. Its [check of the words](../src/steps/audit/contract/references/claims/places.rs)
follows the transfers back to the call. It allows no local owner
in that sentence. The [tests](../src/steps/audit/tests.rs) change
the place or the date in both histories and change the owner in
the drawing. Each change prevents publication.

**Using the copied number does not use the pointer.** In
[first_copy](65/first_copy.rs), the push can precede the print
of `n` since the last use of `first` was the copy. In
[maybe_read](65/maybe_read.rs) the copy happens on just one
arm. On the other arm, the usual [choice rule](63-results.md)
ends the borrow as the arm starts.

Here the star is a built-in dereference of a named reference.
The value read must be a supported copyable value without
references. The rule does not move a value out of a borrow,
resolve an overloaded star or deal with a second assignment to
an initialized pointer. The [mutable result rule](54-mutable.md)
also records changes made through a pointer.
