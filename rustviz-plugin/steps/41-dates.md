# What happens at a cut?

In [change](41/first_write.rs) the reference `before` is still
needed above line 5. Take the first arm. Its borrow ends on
entry. The next operation on `points` is a write on 6. There is
no operation corresponding to the literal 2 between the two.

**Rule.** Keep [41](41-heights.md), with the same language,
answers and drawing. Distinguish a date in the order from
the particular change that can witness an operation. The
distinction affects the inverse, including its check on pale ink.

## D2, E and F · Three orders at one number

Work in one visit. For a loan ending at a dispatch with `k`
preceding operations, the last one already performed is `k − 1`
when there is one. The first operation after the dispatch, when
present, is `k`. There may also be a release after that operation.
Thus all three changes can have number `k`. Their order and
separation follow from [the cut argument](36-with-19.md),
including the test positions in case of several successive
dispatches without an intervening event. A close can also have
cut `k`.

When asking **which dot shows the operation**, first discard
the changes for closes and releases. A release is justified by
its own last demand. It never installs a value or begins a loan.
A close removes a binding. All other marks looked up this way
come from a particular event on this visit. The mark may cite
its supplier, as when the dot of an assignment names an earlier
move. Even then its order is that of the installation. The
[column rule](../src/steps/audit/contract.rs) uses both the
kind of the change and this index. The separate evidence for
replacement destruction still requires its precise drop index.

For the target of a write the installation is unique by the
one destination rule. The input of a self-transfer contributes
no second change. For a borrow its specific source occurrence
determines the one access mark, including when the loan ends
on the same arrow. For a waiting result the chosen delivery
on this visit determines the mark. A mark with several words
still pays for all of them. The ordering and caption checks
are unchanged. Consequently a release cannot advance a write
by a line or separate it from its destruction in the inverse.
Conversely the distinct rows of the release and the write
cannot cause a sound page to be refused as a split replacement.

In [after and several](41/first_write.rs), check the skip whose
very next operation belongs to the continuation, and the
wildcard leg with two releases before its first operation.
The [driver test](page/choices.rs) checks these coincidences in
the histories and the separate positions in the page.
