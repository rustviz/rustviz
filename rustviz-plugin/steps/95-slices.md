# Where did a string slice come from?

In [x](95/say_name.rs) the first argument is written as an
`if`. On one way a copy of `a` supplies a reference to a
`String`. Rust takes a slice through it. On the other way the
literal is already a slice. The two ways give `say` the same
type. Compare the method call below it.

## The second question after [75](75-roles.md)

The first table tells us which reader starts at each child.
It gives `Value(Call)` for every ordinary argument. Even knowing
the form is `If` tells us neither the type of its selected leaf
nor where any conversion is done. Use these rows **after** that
dispatch, for each value reaching a destination.

| Source of the address | Without conversion | With conversion from `&String` to `&str` |
| --- | --- | --- |
| Name | Type of the binding | Copy of that binding supplies the slice |
| Borrow | Type of the place and permission after reborrowing | Shared borrow of a String supplies it |
| Call, method, index | Result in the signature | Same result supplies it |
| Returned field | Reference to this member of the parameter | Reference to the String field supplies it |
| String literal or existing string slice | Already `&str` | No such conversion |
| Block | Follow its tail | Pass the conversion to its tail |
| Choice | Follow the selected arm | Pass the conversion to each possible tail |

* **The supplier is fixed before the destination is considered.**
  [One operation](../src/steps/written.rs) puts a slice on
  the supplying expression. It stops at a leaf, even at a call
  with its own inputs. The implicit [method receiver and temporary
  borrow](../src/steps/written/borrowing.rs) use it too. Removing
  a block or choosing a child decreases the remaining tree. No
  test, statement or sibling inherits another leaf's conversion.
* **Each conversion has an actual input.** At the private
  [Deref call](../src/steps/replay/loans.rs) the moved address
  must have this supplier and origin. Check the region path
  to the result and record the conversion once. The loan of
  `a` in [page](95/say_page.rs) is an input of `page`. The
  result of `page` supplies the slice.
* **Every reference receiver gets the adjusted type.** The
  [page check](../src/steps/audit/contract/basis/blocks/calls.rs)
  reconstructs it from the operation and the last permission.
  Compare it with the binding, return type or actual operand
  [before saving](../src/steps/audit/contract/basis/blocks/arms.rs).
  A save names both that supplier and the received type. Checking
  a call's original result against the save would miss the conversion.
* **The reference into the vector and the slice have different
  sources.** Follow [the three destinations](95/first_word.rs)
  and [the selected argument](95/say_word.rs). The borrow starts
  at `v`. The bracket link names the String whose slice reaches
  the destination. The [installed reader](../../rustviz-lib/tests/common/page.rs)
  pairs those links and checks the vector and destination types.
  Moving the conversion to the borrow, to the save or merely
  [changing the words](../src/steps/audit/tests/paths.rs) fails.

These rules apply to accepted types and positions. A copied
element, an index or range bound, an arithmetic operand and a
field of a product of owned values cannot receive this conversion.
An arbitrary dereference implementation, a choice inside a
partly built product or a borrowed list outside the lesson still
gets a notice. [86](86-tails.md) gives the separate rule for
completion after a brace.
