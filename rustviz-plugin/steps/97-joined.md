# Which argument ends its borrow here?

In [first](97/choice_first.rs) the right input is always `&a`.
When the left one is also `&a`, the right one is the second
borrow of `a`. Otherwise it is the first. In [last](97/choice_last.rs)
the input outside the choice is argument 1.

## A–C · One position on every visit

Take the [input rule](71-joined.md) and the [last transfer](96-arguments.md).
For a borrow that supplies an argument directly, follow any
save back from that argument to its supplier. Exactly one
position of the call has that supplier on this visit. The
source consumes the operand once, the instruction check
follows it through the selected temporary, and a copy in
another argument has a separate read. This statement concerns
the supplier itself. A single borrow kept through a name can
still serve several inputs.

## D · Where the end is paid

Two direct ends at one call can share a return mark only for
the same input position. The [writer](../src/steps/page/branch/order.rs)
includes that position alongside owner and access before
counting repeated ends. Thus the right input of `first` has
one group covering both visits. The other borrow of `a` is
paid only on the first visit. Ordering by input keeps siblings
in call order. The precedence of dependent borrows is decided
before this comparison.

A borrow can share a stroke with its end only when all visits
of the return supply the same uninterrupted run of inputs at
that position. In `first` the last input qualifies. In `last`
the intervening choice separates the first input from its end.
The [page check](../src/steps/audit/contract/loans/order.rs)
requires a unique inverse position from the checked operands.
It tests the actual run on each visit and reads each arrow, dot
and function sign on its own set of visits. Exchanging the two
last uses, argument numbers or issuing tokens is
[refused](../src/steps/audit/tests/paths.rs).

## E–F · What the number means

A number in the sentence still requires another direct shared
borrow of that place on every visit of this sign. The conditional
borrow of `a` qualifies in both examples. The unconditional one
does not. Both keep their exact links. No new claim is made
about which address a call returns or which names a copy keeps
borrowed.
