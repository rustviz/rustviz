# What travels from &String to &str?

In [the second Book caller](../tests/book/c10_07_longest_inner_scope.rs),
`longest` takes two string slices. Both arguments borrow a String.
Before the print, moving either owner fails. Both moves work after
printing. The [tests](coercions.rs) make these edits separately.
In [coerced_inputs](34/coerced_inputs.rs) the same holds for mutable
borrows, even after copying r to q.

## One implicit operation

**An admitted conversion borrows the contents of the same String.**
The [source reader](../src/steps/written.rs) checks the complete
adjustment sequence on a shared reference to a standard String.
Rust follows that reference, applies a shared overloaded dereference
to String to obtain a str place and borrows that place immutably.
The [instruction reader](../src/steps/lowered.rs) requires an
operator call to the language trait Deref, the external deref item,
one type argument String, one operand of type &String and a
destination of type &str. On nightly-2026-05-01 the implementation
in `alloc/src/string.rs` returns `self.as_str()`. The
[contents argument](32-slices.md) applies. A local type called String
with its own Deref could return a literal instead. Neither reader
admits that conversion.

**The conversion has exactly one supplier.** On the source side,
a borrow of a named String, a read of an existing reference or a
call returning &String supplies the value. Keep its original type
and [record its event](../src/steps/values.rs) once. The outer
expression has type &str. Independently, [replay](../src/steps/replay/mod.rs)
consumes a scratch local and forwards its operand to the destination
scratch. No written call, owner, gap or additional source event
appears at this terminator. The two histories must identify the
same converted suppliers.

**The conversion carries exactly its input’s requirements.**
At the operator call, [check](../src/steps/replay/loans/calls.rs)
the edge from the actual argument region to one fresh method
region, and the edge from there to the destination region.
Both must occur at this terminator. Neither a different date nor
another use of the fresh variable is allowed. Thus any demand on
the delivered slice reaches this operand. The [loan check](../src/steps/replay/loans.rs)
requires the input’s last use here, the output’s definition here
and the same origin through both. At each boundary the [existing
check](10-shared.md) compares all required issues with rustc.
[Changing the date](../src/steps/replay/loans.rs) of only one edge
leaves the undated graph unchanged but must fail.

## What the arrow says

**A slice of a result can keep a borrow without identifying its owner
as the source of its contents.** In [after_call](34/after_call.rs),
compare z in the two functions. In share the return of id is converted
immediately. In later only the subsequent read of p is converted.
Both z values hold slices. [The page check](../src/steps/audit/contract.rs)
uses the observed supplier to distinguish the transfers. For a later
copy it compares the stored type with the original result type.
Only the direct borrow in [first](34/first.rs) licenses “into x”.
A result’s signature can require x even when it returns a different
reference.

**A direct borrow still has a dashed arrow.** The hover names the
slice. From an existing reference or a function result, a solid
`slice` arrow delivers the new view. In [str_return](34/str_return.rs)
follow the two signs of id on line 9. One identifies the callee.
The other identifies the slice passed to first. The [page tests](page.rs)
require both and the three underlines. A [separate test](../src/steps/audit/tests.rs)
moves the conversion to a different supplier only in the drawing
input. Publication fails even with unchanged owner and end date.

This rule covers shared conversions on a named owner or through a
shared reference result. An unnamed owner such as the clone in
`s.push_str(&s.clone())` needs its own lifetime and destruction rule.
It stays outside here.
