# A shared view through a mutable reference

In [show](76/item_then_push.rs), `first` borrows an element of the
vector behind `items`. Rust lets us read through `items` before the
print. Inserting a push there fails. The push after the print works.
Using `first` again after that push would keep the borrow alive across
the change.

## Which borrow supplies the view?

* In [suffix](76/part_of_text.rs), `text` has type `&mut String`.
  Indexing needs a shared reference to its referent. In `choose` each
  arm has its own such borrow. The print needs the selected borrow on
  either path.
* In [announce](76/without_spaces.rs), Rust dereferences the mutable
  reference, reaches the string slice through `String` and borrows the
  slice for `trim`. In `original`, `as_str` borrows the `String` itself.
  Each result depends on this input.
* In [keep](76/through_a_name.rs), the input to indexing comes from
  `list`. The earlier mutable borrow of `scores` supplies `list`. Both
  loans are necessary for the print. The later push reserves the
  vector itself, so a further use of `first` would conflict with the
  earlier loan on `scores`.

## Why these claims follow

[Membership](../src/steps/written.rs) admits a fresh shared borrow
through a mutable name at a selected input position. It requires a
shared result from that operand and excludes forwarding through a
temporary mutable borrow. The [index](../src/steps/written/indexing.rs)
and [method](../src/steps/written/borrowing.rs) checks use the resolved
operation, operand types and the compiler's adjustments. A shared
reference in the same position can pass its existing obligations
without issuing a loan.

At an issue, the path to the borrowed place extends the path to the
pointer by one loan. The pointer's receipt precedes the issue. Repeating
the step must reach an owner or a parameter. A copy preserves the path.
At a [call](../src/steps/replay/loans/calls.rs) the result needs the
union of the paths carried by the selected operands. Two paths can have
a common beginning. Count each issue once and preserve the distinct
operand positions. A copied scalar needs this union only up to the
copy. A saved view needs it through its last use.

[Replay](../src/steps/replay/loans/relations.rs) compares those paths,
including private adjustments, with the issues reaching the result in
the compiler's region graph. [The page check](../src/steps/audit/contract/basis.rs)
rebuilds the paths from the typed operations and their receipts. For
each proposed later use it checks the first incompatible access on
every required path. The words name the place behind the pointer on
an indirect borrow and the original owner on a conflict with its loan.
[Tests](../src/steps/audit/tests/answers/returned.rs) swap those roles,
remove the parent, and change the stated owner.

## Limits

This step covers local uses. The three functions returning a view
through a mutable parameter still have notices. Passing a saved
reborrow as a selected input and passing a mutable argument to obtain
a shared result need separate rules. A discarded `&v[i]` has a
further private borrow after the call with no named destination. It
gets a notice. There is no claim about the validity of a string
boundary or the presence of a vector element at run time.
