# Which field does this getter return?

Read [Pair::left and Pair::right](41/named_fields.rs) first.
Both fields are bytes. Follow the dashed arrow from self to the
caller and look at the underlined path. The field number matters
even though its type is the same in both methods.

[Step 57](57-getters.md) extends this rule to any shared parameter
and adds the field name to the arrow.

## The returned place

**On normal return, the reference points to the named field.**
At the final return operand the [source reader](../src/steps/written/borrowing.rs)
requires a shared address. Its place is a field of parameter zero,
the shared receiver. One built-in dereference gives the concrete
struct. Require a local struct with no type arguments. Check its
[closed type](13-wholes.md), the resolved field number, its name
and its declared type. The result has exactly that shared target.
The rule also applies at a final explicit return. It declines a
second field selection, an overloaded dereference, a conversion of
the target and any intermediate use of the address.

The [instruction reader](../src/steps/lowered/borrowing.rs) starts
with a shared Ref, the first argument and the projection
[Deref, Field]. Check the index against the struct definition and
the instruction’s field type against the target of the reference.
[Replay](../src/steps/replay/mod.rs) pairs that number with the
tokens inside the instruction span. A shared reborrow of a saved
address forwards its supplier. The transfer into the return place
must use this supplier. The [page reader](../src/steps/audit/witnesses.rs)
checks the instruction’s field number and finds the receiver and
field tokens afresh within its span. After skipping comments and
grouping, require exactly the ampersand, receiver, dot and field.
In [Flag::kind](41/spelled_field.rs) the spelling is `r#type`.
The comment names the other field.

## Who stays borrowed?

**The method reads the incoming pointer and leaves it usable.**
Borrowing a field behind a shared pointer imposes a lifetime
constraint on its referent. The [loan check](../src/steps/replay/loans.rs)
requires the edge from the receiver’s region to the new borrow
region at this assignment and the path to its destination. Check
each later adjustment in turn. With nightly-2026-05-01, the
built-in dereference crosses a shared pointer. The borrow checker
skips such places when building the loan set
(`rustc_borrowck/src/place_ext.rs`, `ignore_borrow`). Verify that
there is no loan at the instruction. The receiver still has a
closing dot. There is no borrow of the receiver slot to release.

The dashed arrow runs from self to the caller. Its
[sentence](../src/steps/words.rs) names the field. Check its
[direction and meaning](../src/steps/audit/contract.rs), the
[caption](../src/steps/audit/captions.rs) and the
[underlined tokens](../src/steps/audit/witnesses.rs).
The [nested block test](fields.rs) checks that the return place
receives this address before both unrelated Strings are dropped.
The alias receiver in that test uses an explicit lifetime.

**At a call, the signature determines which loans must last.**
In [Title::word](41/saved_field.rs) the field is a String. The
caller passes v, already a reference to t. The loan of t lasts
through the use of z. In [Key::get](41/field_bound.rs) the result
points to self.n, and using it still keeps y borrowed. The
[method rule](39-methods.md) applies without inspecting a callee
body. A direct loan is of the whole receiver.

The [tests](fields.rs) check the two projections, the compiler
edits and the limits of the rule. This step leaves partial moves,
general field access and references stored in a struct for later.
