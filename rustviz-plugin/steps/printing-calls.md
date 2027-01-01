# Which borrow does printing keep?

In [letters](everyday/measure.rs) draw a thick arrow from the
caller into s, another into v. On line 2 show the mutable loan
of v to `push` and the move of s. On line 3 lend v to `len`
with a thin dashed arrow. That loan ends when `len` returns.
On line 4 lend v mutably to `clear`. Only v gets a triangle.
**No arrow from v to `println!`.** What it prints is a number.

In `again` there is a stronger test. The call on line 11
needs the loan of v behind old. The next argument changes v
on line 12, in the very same print. If printing kept that loan
to line 13, the program would be illegal.

## A · Places and values

Extend the five standard [formatting invocations](12-formatting.md).
Each operand is either a whole variable as before, or an explicit
ordinary function or method call returning an integer, a float,
`char`, `bool` or `()`. Its arguments follow the ordinary rules, including
[methods taking a value](everyday.md), inner calls and blocks.
A dynamic count still requires `usize`. There is no further macro
invocation inside the call. Grouping parentheses are allowed on
calls. Captures still denote variables. A wrapper macro, a
calculation as the top expression, a reference result, or even
a Copy option result is outside this extension. See
[the boundary](everyday/print_limits.rs).

Follow the pinned compiler's argument tuple in evaluation order,
first explicit arguments in written order and then captures in
compiler order. This can differ from the order of placeholders.
For a variable take its shared address, even if its type is Copy.
For a call first evaluate it, saving the result in an unnamed
slot. Then take the address of **that slot**. Each formatter or
count receives a reborrow through its own tuple field. Repeated
placeholders do not repeat the evaluation. The usual input and
record identities apply to the combined list.

## B and C · What crosses the later arguments?

At the start of operand i, in addition to the ordinary state,
keep exactly the previously completed tuple fields. Each named
field needs the loan of its slot and all the loans needed by
the reference in that slot, if any. Each computed field needs
only the loan of its private scalar. The scalar type has no
lifetime or destructor. Each field is needed through the sink
because at least one constructor uses it and that constructor
ties its input to the packaged result. The sink's signature
carries none of these demands out. Independent uses can still
need their suppliers.

Induct through this list. The ordinary argument lemmas cover
each nested call up to its own normal return. Extend the
[tuple argument](15-printing.md) by one fresh address each time.
Its region reaches the sink through the record array. A private
scalar is disjoint from every place a student could name. It
cannot be a supplier of a reference. Deleting that private loan
from the *display* therefore changes no answer at a break. In
`waiting` on lines 22 and 23 the formatter already holds view
and needs its loan of label. It never needs the vector itself.
The borrow for `pop` has ended. The fallback can ask for `v.len()`.

The induction also applies inside the evaluation of operand i.
An insertion in one of its blocks faces every previous named
field and the ordinary demands within the block, including any
unactivated reservations. Later fields are future operations.
For instance, in `println!("{n} {}", bump(&mut n))` the capture
is still to come when `bump` borrows n. The reverse order would
forbid the call. A temporary address can outlive the loan it
once carried. In [totals](everyday/printing_calls.rs) coercing
`&mut n` to `&i32` on line 46 needs storage until the end of
the invocation on line 51. Its loan ends when `two` returns.
Line 47 can therefore borrow n again. During lines 48 and 49
both `advance` and `println!` are waiting. The former needs n
exclusively. The latter needs the slot r and its loan of title.
The following `clear` still needs r after printing.

Keep the silent read test for any arithmetic inside a call.
A scalar forwarded through another scalar call still has no
separate transfer mark. In `changed`, the second argument could
replace the operand before the outer computation finishes. The
first read cannot silently stand for the new n.

## D1 · The independent readings

The [source walk](../src/steps/written/format.rs) pairs the
template with the original expression spans, checks the generated
addresses, tuple and records, and recurses on the written calls.
An explicit field consumes its delimiter, optional label and
complete token interval. Internal commas thus belong to the
expression. Only a variable can have its site in the literal. A call result supplies its own
event to this position. It never supplies a loan of its receiver
to the formatter. A public address before another call takes its
own token date. The final run of names, including captures, keeps
the old completion date. No argument can intervene in that run.

Read [MIR](../src/steps/formatting/instructions.rs) backwards
from the actual sink through the constructors,
the array and the tuple. In reverse field order recover each
generated address. A variable still needs its exact named place.
For a temporary require the scalar destination of the preceding
ordinary call at that expression. Account for its entire storage,
one producer, one address and no other use. Check the intervening
ordinary instructions separately, including the producer. The
address and the tuple input must agree on the local and its type.
At the sink collect the saved events in tuple order. Requiring a
consecutive string of public borrows would lose calls between them.

For a reference temporary whose storage ends in generated code,
check its original declaration inside a consumed operand and the
context of the end after the sink. The source lifetime scope
and the instruction span both map to the closing delimiter.
There is no insertion in the hidden suffix. A separate comparison
of the actual points still distinguishes the end of a loan
within the expression from the lifetime of its storage.

For every private result address, as for the private array,
[require](../src/steps/replay/loans/format.rs)
the exact issue at its reserve, witness the transfer edges to the
sink and include the loan in the complete before and after sets.
Only after these tests project to public issues. The public loan
behind a named argument still needs its ordinary end and keeper.
A misplaced end on either side of a later call would disagree
with the compiler at an intermediate instruction.

## D2 · Can a missing result escape both walks?

The [page reader](19-answers.md) receives the typed program and
the ordered events. Visit expressions in evaluation order. At
each call, after its children, consume the next call event.
Check the path, definition, result, arity, position and whether
a completion is due. Where due, it immediately precedes this
call and lies on the last row before grouping. Exhaust the list.
For each formatting field retain the event recovered from its
name and byte position or from its producing expression. Require
exactly those events in order in the sink and match the records.
This distinguishes two occurrences of `len` even if both return
the same number on the same row. Agreement of both histories on
a permutation would be insufficient.

From the final run of names recover the dates independently.
Charge each private address once at the end of its argument,
each public one at its date, and each ordinary call and its
inputs as usual. Only the original blocks under the expansion
contribute statement margins. The public operand events and
their consumers give the waiting intervals, so the [holder
test](../src/steps/audit/contract/basis/chains.rs) can include all
their demands without seeing any private scalar storage.

## E and F · What survives projection?

Each address of a variable has the normal shared marks. An
earlier address may now precede its end by several rows. The
arrow and its end refer to the same occurrence of the sink,
including when the link is to a capture. The ordinary call
rules still require every marked input, receipt and end inside
a scalar producer. Its result goes straight into another call
under the existing omission. There is no named lender for the
private scalar. A reader can thus recover the required transfers
and the answers at every break without learning the private
slot numbers or even the number of uses in the template.

In [the vector program](../tests/book/c8_06_vec_push_string.rs)
the thin arrow reaches `len`. In [the rectangle program](../tests/book/c5_09_can_hold.rs)
two arrows reach `can_hold`. In [label](everyday/printing_calls.rs)
there are three addresses and four records. The number of calls
to `len` is one. Only n is borrowed by the format itself.
