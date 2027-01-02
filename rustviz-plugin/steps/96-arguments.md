# Where does the argument arrive?

Follow the two calls in [say_number](96/say_number.rs).
In `x` the chosen reference goes to a temporary inside each
arm. On this compiler a final shared reborrow after the join
fills the argument. In `braced` the arms fill it directly.
In both functions the first sign for `say` belongs at the
literal. The literal has no read event to put a sign on.

## When does an argument need its own sign?

In [choose](110/from_pointer.rs) the first argument is the
reference `p`. The second is an integer. On the right arm
`*p` copies it from `b`. The star, arrow and receiving ƒ
all identify that copy. There is no further delivery on
the arm.

Count the [visible inputs](../src/steps/page/branch/table/marks.rs)
on each visit. A binding, a borrow, a copied pointee, a
construction and a marked result supply an arrow. The
receiving sign at its tip explains the selected input. A
literal, a computation and a scalar forwarded straight from
another call need a separate receiving sign. The
[reader](../src/steps/audit/contract/results.rs) checks the
supplier and destination of the transfer when the input
has a source, requiring its absence for the directly
forwarded scalar. The [tests](page/choices.rs) distinguish
both cases on the same call.

## Which transfer finishes the arm?

Start with the [position](75-roles.md) and the
[type after conversion](95-slices.md). For a choice supplying
a value the following table applies on each normal visit.
The first common block of the arms is still the join.

| Consumer | No enclosing adjustment | Block adjusted inside arm | Whole choice adjusted |
| --- | --- | --- | --- |
| New local | Install in arm | Install after block closes | Install after join |
| Replacement of a reference | Move after join | Move after join | Move after join |
| Assignment of a value | Save in arm | — | — |
| Built-in update | Save right input in arm | — | — |
| Return to caller | Deliver in arm | Deliver after block closes | Deliver after join |
| Direct argument | Save in arm | Save after block closes | Save after join |

An assignment from a saved value follows the join. A built-in
update reads its target after the right input. A choice or block
within an arm inherits the pending destination. The first delay
encountered **from the outside** wins. A pair of braces without
an adjustment introduces no delay. The adjustment of the outer
function body in [88](88-larger.md) precedes its own close.

The dashes concern reference adjustments only. For an operand
inside a calculation, a field, an element of a product, a key or
a range bound the [position check](../src/steps/written/branches.rs)
still excludes a choice where a partially evaluated value would
have to cross the test. The receiver is operand zero in the
compiler. The [numbers on the page](69-witnesses.md#the-receiver-and-the-written-list)
start at one inside the parentheses.
The [limits on receivers](83-arguments.md) still apply. For a
[call that supplies a whole argument](119-result-places.md#one-call-inside-another),
apply the table at each call. To find the place that first
receives an arm’s value, work [from the tail out](119-result-places.md).

## Three checks

1. [Defer a destination](../src/steps/values.rs) exactly at
   an adjusted block or choice. Its tail now supplies an operand.
   Resume the destination once, at the adjustment. Induction on
   enclosing expressions gives the outermost delay rule above.
   The terminal expression stays with the operand through each
   step. A literal has its own token in place of a producer.
2. [Walk once](../src/steps/replay/outline.rs) from the receiving
   expression to that leaf. Keep the first delay and every
   intervening adjustment. From the actual receiving local
   [check the steps backwards](../src/steps/replay/control.rs),
   including the exact mode of each reborrow. In
   [play](83/give_a_point.rs) the final one is a reservation.
   For [part](96/say_part.rs) follow the index result. For
   `all` follow the converted borrow. A save at the join
   requires the common transfer and the selected supplier.
3. [Recover the cut](../src/steps/audit/contract/basis/blocks/arms.rs)
   from source extents and instruction positions. A save on a
   continuation must agree with the adjustment, receiver and
   exact supplying leaf. The [mark](../src/steps/page/branch/table/position.rs)
   stays with that supplier on every arm. For
   [append](96/add_name.rs) compare the literal on line 5
   and `trim` on line 6. Giving either the other's token,
   [moving a cut or redating the literal](../src/steps/audit/tests/paths.rs)
   prevents publication.
