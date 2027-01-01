# 60 · Which field did the print borrow?

In [two addresses](60/field_prints.rs), read the arrows on the first
print in order. The first takes the address of a String and the
second takes the address of a number. **Neither transfers a value.**
There is one closing dot for the owner. In `survives` there are
two different questions at return. The print has finished with
the field. The whole is still borrowed.

## Which functions?

Keep [the preceding calls](printing-calls.md), including the
rules for format strings, counts, captures and the compiler's
expansions. In the final run of **named addresses** also admit
explicit `p.x`. This means no computed input follows a field in
argument evaluation order. Placeholders can of course be in a
different order. Take exactly the local name, dot and named
field, allowing trivia. The local or parameter holds a
[whole](13-wholes.md) value of a local struct. The field is
immediate. Both expressions are unadjusted. The usual spelling
and file limits apply. The field can itself hold a whole value.

The two written names and the dot together may occupy at most
512 UTF-8 bytes. Do not charge comments, spaces or extra lines.
Check this before repeating the name at every break where that
access explains a loss. Recount a refusal from the two HIR tokens.
A subscript is bounded separately by the number of bindings.

This changes a single operation. There is no new form of
construction, place written to, saved named reference or transfer
by value. A numbered selector, update from a base, second selector,
selection through a pointer or temporary and pattern remain
outside. See [the boundary](60/field_limits.rs).

Why stop the moment a computed input follows? In
`println!("{} {}", p.x, size({ … }))` the first address may span
a place to insert a statement. A short borrow of `p.y` there can
succeed even if one of the same kind on `p` fails. The rule above
needs no special case for deciding which statements in a later
call would matter.

## A · What changes in the history?

The subject of a borrow can now include a selection. Distinguish
the receipt of the whole, the identity of the field (definition
and index), the type stored there and the two name tokens of this
occurrence. The tokens distinguish two uses of the same field.
The binding distinguishes two locals with the same spelling.
Formatting can reuse one address in several records. Its **own**
tuple indices are independent of the selected field indices.

In [the source walk](../src/steps/written/format.rs) take the
operand of the generated shared address, resolve its base as a
visible local and check the selection with type checking. Match
the spelling against the explicit argument tokens. A named argument
can add another identifier before `=`. A capture cannot supply a
selection. A width or precision count needs the selected type
`usize`. Evaluation and pricing are as for one plain address.

Go the other way from the sink in
[the instruction walk](../src/steps/formatting/instructions.rs).
Follow each input tuple element to its own shared Ref. Require a
named local and one Field projection of its struct, look up that
index in declaration order, instantiate its type and match the
projection type and the pointee. Recover both names from the
original byte interval. The backwards walk knows already whether
a scalar producer followed. No projection is admitted on private
storage. Check again at reserve against the complete borrowed
place in rustc's borrow set, including the projection. Record its
own issue, region and position before following the tuple into
the records and checking the sink as in [12](12-formatting.md).

The whole receipt can supply that address. Initially every
installation is full. Construction installs all the fields, and
a mutable call can change their contents but on normal return
leaves a valid whole. Every transfer out and every replacement
is still of the whole. The new operation borrows, so the induction
continues. In particular there is no independent field move path
required by this address. On the pin, `gather_statement` in
`rustc_mir_dataflow/src/move_paths/builder.rs` creates a path
for the Ref's destination. The shared Ref does not move its
operand. Keep the existing check for an unexpected child of a
named move path. Closing and overwrite still owe precisely the
destructions of [13](13-wholes.md).

## B and C · Why one line suffices

Each selected loan starts after the last computed input, if any.
Nothing from its reserve through the sink can open or close a
source block, change an owner, transfer ownership or supply a
name. Only more shared addresses, private packing and the sink
remain. No field carries a reference. The sink has a closed result.
Thus the keeper is exactly this waiting operand up to completion.
All such loans end there, including repeated addresses of one
field. Require no insertion cut during this interval. Each issue
remaining on this column after the return must be a loan of the
whole. It need not be of the same kind.

At a break, a short shared or mutable borrow of the whole therefore
meets exactly the old tests. For any accessible direct field the
two tests coincide with the whole's. Initialization is all or
nothing, mutability comes from the binding and the only live loans
on it are of the whole. A future print of a field does need the
whole present in this fragment. It therefore blocks a proposed
move of the **whole** until the next installation. This inference
would be wrong for a move of a sibling. The line answers for the
whole, including the old by-value and replacement questions. It
makes no offer to move or assign a field.

An extra use of an earlier reference is a different question.
A shared address of `p.x` overlaps `p`. It can be the first
invalidation of a mutable loan on `p` even though its own
lifetime ends before the next break. It is compatible with a
shared loan and with the reservation phase of a receiver.
Apply the existing first-conflict and ancestor tests to this
access, with rustc's actual invalidation for the instruction.
In [the last example](60/field_prints.rs) the explanation must
name the **field** on the conflicting line. A later end or
replacement cannot change the first obstruction.

## D1 and D2 · A name needs a subject

Recount written selections from the actual HIR, including those
inside the admitted expansion. Require one occurrence for each
selected event and conversely. Check the base declaration,
selector, compiler field identity, type and tokens. Look up the
shared address in the expansion's actual input tuple. Its position
must name that very issue in the call at the enclosing source
location. Independently
pair the typed format operands in order with the numbered
operations, check the final run, date and completion, and
rederive intervals and losses as in [19](19-answers.md).

| Words or ink | Required answer |
|---|---|
| `p.x` on a thin dashed arrow, also in its dot and hover | This issue takes that field of that binding. This operand of that call is its keeper until completion. Link the two tokens and call. |
| “After that, p is still borrowed.” | A different issue on the whole survives all simultaneous ends. Never take this subject from the outgoing arrow. |
| “p.x was borrowed immutably on L…” | That occurrence is the first obstruction on the relevant path. Use the first row of the actual operand even if the print is on another row. Link both names. |

Read the sentences back against those subjects. A true borrow
of another String in the very same call does not qualify.

## E and F · Reading two arrows

Give a selected operand one dot and a labelled call arrow with
the duration in both hovers. As for other final addresses, charge
the end to the outgoing transfer. All subsequent inputs are
consecutive nonmoving column inputs of this call, with no
intervening end, close or break. Ends at this completion are
simultaneous. No extra mark for a hidden tuple or field drop.

Write the binding's heading including any ordinal, a dot and
the field spelling. Reserve the width of the whole label on the
call side of the column. Its baseline is above the shaft, clear
of the endpoints and the preceding track. Two such arrows from
one column have overlapping interiors and so use different
tracks. Check the text as a child of exactly this arrow with
its required position, style and clearance. Demand the actual
colours and source links in both panels. An absent or extra
label, a swapped field or a right sentence on the wrong arrow
cannot spend the obligation.
