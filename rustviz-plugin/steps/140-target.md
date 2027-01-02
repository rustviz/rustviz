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
