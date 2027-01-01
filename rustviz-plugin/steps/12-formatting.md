# Formatting whole variables

In [copies](12/borrowed.rs), follow the arrow out of x on line 4.
On line 6 `println!` borrows r and q. Both still need the original
loan of x. Hover over the arrow back to x. It links **both** captures
and the original borrow. Now look at `still_needed`. There is no such
arrow on line 12. Copying r on the next line still needs x.

## Which expressions count?

**Every admitted invocation has a known expansion and a closed result.**
The [identity checks](../src/steps/formatting.rs) require a direct
standard `print!`, `println!`, `eprint!`, `eprintln!` or `format!`.
Check the resolved definition, expansion ancestry, call site, inner
formatting built-in and compiler desugaring. An empty line may delegate
to the corresponding print macro. Each reader charges every original
bang except the one in `!=`. See the alias in [printing](12/printing.rs)
and the rejected wrapper in [formatting](12/formatting.rs).

The template must be a string literal, except for an empty line.
Arguments are whole variables of the preceding steps, including
references. Allow captures, positional or named arguments and
`usize` counts. A count through a reference would need a further
dereference and has a different lifetime argument. It stays outside,
as do computed operands and forwarded expansions. At this step all
formatters come from the library. [Step 15](15-printing.md) also
admits the program's own implementations for closed whole types.
[Printing call results](printing-calls.md) extends this rule with
private addresses and statement breaks inside later arguments.
The claim assumes the pinned compiler and standard library and
concerns normal returns. A formatter, count conversion or write
can fail. The page makes no prediction of the text printed.

## Why does each address match?

**Each evaluated argument has one source address and at least one
record.** In [templates](12/templates.rs), the first call evaluates
the explicit y before the captured x. It makes two addresses, three
records and four substitutions. Two explicit occurrences of n on
line 7 of printing instead take two addresses.

On the pinned toolchain the format expander interns a capture in
the argument list. AST lowering takes the addresses in list order
and constructs one record per used argument and conversion, reusing
tuple fields. See `rustc_builtin_macros/src/format.rs` and
`rustc_ast_lowering/src/format.rs`. The [source walk](../src/steps/written/format.rs)
follows the two generated bindings by identity. It checks each
field number, resolved constructor, and the compiler-generated
unsafe call with its byte template and record array. The literal-only
case goes directly through `Arguments::from_str`.

The [instruction walk](../src/steps/formatting/instructions.rs) works
back from the standard sink. Follow the moved Arguments, array
reference, array members, constructor arguments, reborrowed fields
and tuple back to the original places. Check the types and lengths,
constant data shape, bindings, inspections and storage. Each private
local has just one producer. Its uses belong to that invocation.
An unwind can also drop its private owned result. Account for the
generated debug roots separately, even if the program calls a
variable args. Compare the two histories including constructor
order, field indices, operand identities, spans and byte count.

## Which loans reach the sink?

**The sink needs each argument address and any loan behind it.**
For a plain x the tuple field contains `&x`. For r holding `&x`
the field has two regions. Borrowing the slot r issues a new loan.
The inner reference retains its old origin. Shared references,
tuples and the array preserve these demands covariantly. Each
constructor takes a shared input and returns an Argument tied to
its lifetime. For a reference input, well-formedness also requires
the inner lifetime to cover that borrow. Even `from_usize` has this
input-to-result tie, though it stores a number. `Arguments::new`
ties the template, array borrow and elements to the result. See
`core/src/fmt/rt.rs` and `core/src/fmt/mod.rs`.

[Replay](../src/steps/replay/loans/format.rs) requires every transfer
path at its actual producing instruction, in type order. It checks
the final constraint to the fresh input at the sink. It checks
each reserve against the borrow set and issue facts, including the
separate borrow of the record array. Shared dereferences introduce
no further issue. Demand for each new loan runs from its reserve
through the sink. Demand through r continues there from the read of
r. The call has no outward lifetime. No later operation on private
storage needs a reference. The [compiler graph](../src/steps/replay/loans/relations.rs)
also rules out an extra origin at a public reference or a local
loan reaching a universal bound. A later use of r or a copy can
still require its own origin.

**The [insertion rule](11-calls.md) is unchanged.** There is no
statement insertion inside this template or its plain operands.
Before the invocation, each captured or explicit reference is a
future read. After the sink only independent uses can keep the
original loan alive. Check the complete compiler sets before and
after each instruction, then project away the array loan. The
ends at a single return are simultaneous.

The two boundaries of a **tail** deserve separate checks. Give
`println!(...)` its own invocation site. Give the tail all of its
grouping parentheses too. The call can be alone on line 4 between
an opening parenthesis on line 3 and a closing one on line 5.
Only above line 3 and, for unit after adding a semicolon, below
line 5 can a statement be inserted. HIR can lose both parentheses
because the generated expression lies in a different file. The
[block rule](2-values.md) recovers them between the preceding
statement and the closing brace. Only
trivia and empty statements precede the opens, only trivia follows
the closes, and the counts match. An explicit return already has
its entire statement span. The second reader also checks that
every proposed insertion interval contains only trivia and empty
statements. The [grouped tail test](check.rs) dates the call,
discard and gaps separately.

## What does the drawing show?

**All the addresses precede one completion on the invocation's
last row.** Each direct arrow and dot can include its own end
under the [ordinary rule](11-calls.md). In `side` on line 23 of
[borrowed](12/borrowed.rs), x and r share a height. Only the
earlier loan of x through r earns an arrow back. That arrow
links all the operands keeping the earlier loan alive. The
[writer](../src/steps/page/describe.rs) uses the source prediction.
The [reader](../src/steps/audit/contract.rs) reconstructs which
links are due from compiler replay. Captures use the compiler's
name span, or the literal when that is the span available. The
source stays a single string token. No text search is needed.

Printing supplies unit. A surrounding block can delay delivery
until its brace. The standard formatter makes one String and
`must_use` forwards that owned result. Neither step extends an
input loan. In `replace` on line 8 of formatting, the borrow
finishes before the old String drops and the new String arrives.
On line 9 the discarded result drops at the statement terminator.
