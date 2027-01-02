# 140a · How short can the name of an old field be?

A correction to the support rule of 100. Consider `title` in
[140/covers.rs](140/covers.rs).

```rust
if c { see(&b.book.title); }
b.book.title = s;
read(&b.book);
```

The old String is dropped. Its enclosing Book is *still the
same Book*. Yet the set of all terminal fields under each of
the two paths, annotated by the visits at this replacement,
is exactly the same. A rule that tests agreement of leaves alone
can print “b.book is dropped here.” The agreement can hold
through any number of one-field records.

## The domain of a statement

Keep the conventions and hypotheses of steps 100 and 113.
There is no change of class. The products discussed here
exclude per-variant accounts, which keep their selected paths.
Prefix includes equality. Write `u` for the place whose contents
are being replaced. At an exit take `u` to be the whole owner.
For a balance after a change take `u` to be the whole owner too,
since the question concerns everything left.

There is one common destination at a replacement. Indeed the
source key of the incoming mark fixes the installation and the
typed selection fixes its field path. The previous account on
each paying visit must be at this installation, with this
destination. A visit can lack the previous account without
lacking the installation.

For a product **only name descendants of `u`**. On this
restricted tree take the maximal complete subtrees of equal
nonempty support, in declaration order. As in 100, all leaves
count, even one that never has an old value to destroy. When
`u` is a field, `u` itself is a possible name. The owner as a
whole keeps its ordinary special cases. No similar restriction
to the written field applies to balances. For example, after
moving the other half of `n`, the remaining complete half
really can be called `n.right`.

## Correctness

**A–D.** The source histories, comparison with MIR, gaps and
support sets are unchanged. The destruction invariant already
puts each payment under the correct `u`. In particular no account
of leaves may by itself justify choosing `u`.

**E.** On the frontier, membership and absence on each visit
are exactly those of the payment or balance by the previous
invariants. Induct on height inside `u`. A leaf with positive
support supplies its own name. At an internal node we can
replace all child lists by the node if the support agrees on
*every* leaf and the node admits a name. On each paying visit
the node is then complete, and the event concerns that node
because `u` contains it. If the supports disagree the child lists
already give the exact ordered partition. No leaf outside `u`
participates, even in the induction. The maximal nodes are
incomparable, unique and cover every due leaf. Lifting the
result over the visit masks therefore preserves the exact
claim, including either, may and definite cases.

**F.** The renderer bounds its upward traversal by the actual
causes of the drops. The page reader takes the destination
instead from each incoming change, including those on visits
that owe nothing. It checks the shortest permitted prefix of
the next supported terminal path against its entire expansion,
skips that prefix and continues. By the partition above this
recovers exactly the same ordered names. The identified drop
must also precede the write on the correct column. The
unchanged comparisons of words, links, support and position
now rule out naming a parent with exactly the same leaves.
The straight reader already uses the selection on an intact
replacement and filters the final full parts within the
target on a partial one.

## Which occupant?

On every ordinary visit the old value and its path are known
before the installation. If the old object is a complete
field on *every* visit, keep its ordinary sentence. Equality
of the source target fixes the printed place even if the
group is collapsed, and equality of field type fixes the
String case. Conversely to keep this sentence the painter
requires a full old receipt at each field destruction. The
reader requires an intact occupant at each incoming field
write, with one and the same ordinary claim. Both still
account for the entire payment list. Otherwise speak of
the **old** values of the parts in the partition, with
their individual supports. The adjective also applies on
straight visits and at the delivery of a saved result.
Departure retains its original meaning.

The parent test has no analogue at a move or a borrow. In
[140/lineage.rs](140/lineage.rs) compare `leaf` and `parent`,
then `reader` and `look`. A move records the operand. The
explanation can omit a descendant already accounted for
by its missing ancestor. It cannot substitute the parent
for a move of the child, since the parent is then partial.
An issue fixes its own path and is needed again at its
release. The final holder comes from propagation of *that
loan* to its last use or transfer. These identities survive
a common column. At a join only coincident ends of the
same issue can be read as a common release. At scope exit,
in contrast, the two payments can really have the same
name as the domain now extends to the entire binding.

There is a further check in the installed examples. Read the
sequence of selectors from the left side of the written
assignment using an independent parse. On a prior-value
mark at that destination require links for the base and
the whole sequence, in order. Parse each of the printed
old names back to at least this depth. Even agreement on
a shorter root with the very same glue cannot pass this
check.
