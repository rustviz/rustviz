# Is middle the start or the end?

In [two_halves](64/two_halves.rs), `middle` is copied twice.
On line 4 it gives the end of the range for `left`. On line 5
it gives the start of the range for `right`. The call to
`Index::index` borrows `line` in both cases. Try moving `line`
after the first print. The second print still needs it.

## Read each endpoint where it is written

**Each range supplies a single key.** Rust builds the key from
the expressions for its written bounds, in order. The
[source reader](../src/steps/written/indexing.rs) checks the compiler
expansion, the record type and its field names. For each supplied
field it reads one expression of type `usize`. The
[instruction reader](../src/steps/lowered/indexing.rs) looks at the
actual aggregate type. The [replay](../src/steps/replay/mod.rs)
follows that value into the second operand of the index call. A
position in a vector goes straight into the call.

| Written key | Aggregate | Fields in order |
| --- | --- | --- |
| `..` | `RangeFull` | none |
| `..b` | `RangeTo` | end |
| `a..` | `RangeFrom` | start |
| `a..b` | `Range` | start, end |

**The number of fields cannot tell the two single bounds apart.**
The [independent reading](../src/steps/audit/contract/basis/declarations.rs)
looks up the key type at the subscript. The
[check of each operand](../src/steps/audit/listing/fields.rs)
matches every field to its own expression. The page checks the
name, position and role together. If both accounts exchange the
roles of the two copies, the [test](../src/steps/audit/tests.rs)
requires the page check to refuse the change.

## Which value stays borrowed?

**One endpoint can itself use an expression.** For `..limit(middle)`
Rust supplies the range record. The call inside it still belongs
to the program. The page reader visits the written expression and
checks its full extent and completion date. The [tests](indexing.rs)
cover a call, a calculation and a bound on a separate line.

**The resulting slice needs only the receiver.** The [index rule](55-index.md)
checks the shared receiver, its result and the instantiated lifetime at
the call. Neither endpoint contains a reference. In
[first_bytes](64/first_bytes.rs), `text` inside `prefix` is already a
shared reference. Rust borrows through it. The region constraints
link the two references without issuing a fresh loan on that binding.
In the caller, the owner of the string must remain borrowed through
the print.

**The same condition passes through a call.** In
[from_byte](64/from_byte.rs), the slice starting at `offset` is the
argument of `first_byte`. Both operations keep the borrow of `line`
alive. In [slice_again](64/slice_again.rs), follow the loan of
`text` through `view`, `word` and the full range. The final print is
its last use.

**In the Book, the call and the body have different requirements.**
The [caller of first_word](../tests/book/c4_09_first_word_str.rs)
already draws. Its whole-string argument uses `..`. In the function
itself the two subscripts are over `&str`. Both key forms now have a
rule. The loop, the pattern that binds names and the early return
still need their own rules.

These statements describe the path where the operations return.
A byte position can be out of bounds or split a UTF-8 character.
The page makes no prediction about either. The rule concerns the
standard immutable operations on a named string or string slice,
including a shared reference. A new borrow through a mutable
reference still needs the rule for mutable inputs.
An inclusive range, an explicitly built key, a write through an index
and an array slice require separate checks.
