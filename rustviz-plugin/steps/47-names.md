# When the call and the variable have the same name

Read [the getter](47/same_getter.rs). The new binding name comes
into scope after its initializer. The result of name() can go to
name. Later the copy still comes from name(). A read of that copy
after the move would need the same loan of book.

## What the parentheses mean

**The label of a bare call is distinct from every binding with
that name in the function.** The [drawing](../src/steps/page/describe.rs)
builds the callee's label from the tokens of the written path.
Remove spaces and comments as before, keeping the spaces around
`as`. For a single identifier, compare the spelling without an
optional raw prefix to the compiler names of the bindings. Use the
compiler's identifier normalization. On a match append `()` to the
call label. A Rust binding cannot include either parenthesis.
The label identifies the call in the sentence. The parentheses
say nothing about the number of arguments.

Check all bindings in the function. This includes the binding
about to be initialized, a name introduced inside a block and
a name visible only on another path. The label continues to
work after the original occurrence, even in a sentence about
a copy or an expired reference. Numbered names for successive
bindings keep their numbers.

**The source and the operands do not change.** A call still
has the same event index, function token, input positions and
destination. Follow the two calls of take in
[the number example](47/same_number.rs). Both labels say take().
The original tokens identify which is which. The qualified
crate::take and the invocation println! already have distinct
spelling. Keep those labels. In [the String example](47/same_owner.rs)
look for the name in the contribution to Some and for the raw
keyword.

## Checking all the uses of the label

**A sign and both ends of every arrow use the label of their
own call.** The [page reader](../src/steps/audit/contract/results.rs)
starts from the call path in the checked history. It lexes the
assembled spelling and tests for exactly one ordinary or raw
identifier. On admitted paths this is the same case tested by
the writer. A qualified path retains punctuation and each
macro path includes the exclamation mark. The [check of the
marks](../src/steps/audit/marks.rs) and the [check of the
words](../src/steps/audit/captions.rs) both use the reader's label.
Try taking the parentheses away from all the captions and
attributes at once in the [publication test](../src/steps/audit/tests.rs).

**A label supplies no facts about a return.** Compare [the three
calls named as_str](47/same_slice.rs). The [resolved method](38-views.md)
and its checked receiver allow the claim about a particular String.
The local function can return a literal. Its signature alone never
identifies a particular referent. The [page tests](page.rs) check
the distinction.

This rule separates call names from binding names. Two calls can
still share a spelling, and different identifiers can look alike.
The source links distinguish occurrences. No membership rule changes.
