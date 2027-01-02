# A slice of a String field

In [Book](50/book_name.rs), `name` returns a slice. Its neighbour
`author` returns a reference to the String itself. Follow the
arrows from `self`. The short form `&self.name` has both a field
address and a conversion in it when the result type is `&str`.

[Step 57](57-getters.md) also covers a slice of a field of a
different shared parameter.

## Inside the method

**The base is the shared receiver and the field is a String.**
The [source rule](../src/steps/written/borrowing.rs) checks the
receiver, the built-in dereference and the declared field in
the local struct. The [outer expression](../src/steps/written.rs)
must have the exact adjustments from `&String` to `&str` in
[step 34](34-coercions.md). A tuple index works too. See
[Caption](50/title_slice.rs).

**The address reaches the return place through the standard
conversion.** The [instruction rule](../src/steps/lowered/borrowing.rs)
checks the projection from the first parameter and the field's
declared type against the destination of the borrow. The address
of a String can have a different type from the return place only
on the private route to a slice. Replay follows the actual
operand of the implicit call to String's Deref. The [loan check](../src/steps/replay/loans.rs)
requires the edge from the receiver, both dated edges of the
conversion and the constraints on the return value. Reborrowing
through the shared receiver creates no local loan for this field.

**One read of the receiver supplies the whole result.** This adds
a source to the rule in step 34. The [source history](../src/steps/values.rs)
reads the receiver once and records the conversion on that read.
[Replay](../src/steps/replay/mod.rs) consumes the single projection
and forwards its supplier across private reborrows and the implicit
call. No other supplier appears. Thus [step 41](41-fields.md) still
gives one arrow on the row of `self`, even when the field name is on
the next row. There is no separate column or edit inside the call.

**The sentence distinguishes the two return types.** In the
[pointer definitions](../src/steps/replay/loans/pointers.rs) a call
to the operator is distinguishable from an ordinary reborrow.
The [page check](../src/steps/audit/witnesses/holders.rs) follows
the supplier and this distinction through anonymous pointers.
A read of a named pointer starts a new operand. The return place
must have the original read of `self` as supplier, with a conversion
exactly when the history records one there. [The field tokens](../src/steps/audit/witnesses.rs)
must agree with the borrow instruction. [The arrow](../src/steps/audit/contract.rs)
must agree with the written field and conversion. The [tests](../src/steps/audit/tests.rs)
alter the sentence, both histories and the private route separately.

## At the call

**Only the signature establishes which inputs the caller must
keep available.** In [the saved reference](50/saved_name.rs)
`owner` already borrows `item`. A use of the result keeps that loan
alive. In [the two-input method](50/choice_name.rs) the getter
returns a slice of one field, but its signature requires both
inputs. Try using `text` after replacing `other` and moving `book`.
Compare the [edits](witnesses.rs) with the [drawing](page.rs).

This step covers a direct returned shared field address, with
the existing String conversion. Reading a field by value, moving
part of a struct, and saving a borrow of a local field for later
are outside this rule.
