# The order of two short circuits on one row

In [earns_credit](84/two_checks.rs), three visits suffice.

```rust
ready && points[0] > 1 && !title.is_empty()
```

| Visit | First right side | Second right side | Last need for the loan of book |
| --- | --- | --- | --- |
| 1 | read | read | the call |
| 2 | read | skipped | the second choice |
| 3 | skipped | skipped | the first choice |

The page check refused this as “arms out of source order”.
rustc accepts the program. On visit 3 the first skip settles the
second decision too. A release seen only on visit 3 is a subset
of the visits to the second skip. It precedes every mark for
visit 1 of the second test. It is still a release of the *first*
choice. The two releases cannot be exchanged. In the example
mixed with two local books in [selected](84/scores_and_titles.rs)
both releases on the first skip precede the first join.

The earlier argument about **distinctness** of arms in
[80-short](80-short.md) holds. It does not give disjointness or
even rule out containment. Read **both ends** of the interval
when checking sibling order.

A track with the rings for a choice is shared by all its visits.
A track of one arm cannot also belong to its sibling. On each
compiler visit, the independent order of effects and boundaries
puts the tracks of an arm between that split and that join.
Only there can the test for earlier and later siblings add a
constraint invisible to any single visit. In that interval,
require increasing source row, then arm, as before.

A name first supplied in the arms can have only a lower ring.
Even in that case a previous choice whose result has just been
tested has a join. Read backwards from the lower ring to the
last common boundary. No proper arm can contain a boundary
shared by all visits of the choice. An earlier mark whose
support is a proper subset must itself come from a choice that
has joined in the meantime. If that earlier choice was in just
one arm of another earlier choice, use the enclosing join.
If it were still open the new choice would be inside its arm,
so that arm would include *all* visits to the new choice.
A hidden choice has no mark in either arm. Thus no earlier
partial mark can affect this order test. A preceding common
boundary can be used with or without an upper ring.

This leaves the other checks in force. Every visit still needs
its own order in compiler time, every choice still needs the
right columns and ordered lanes, and every release still needs
exactly its prescribed support and date.
