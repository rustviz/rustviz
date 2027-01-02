# What does agreement establish?

Consider a pair whose first field is `{ 3 }`. Forget the braces in
the page writer. The constant still has the right value, every
operand reaches the right place and both histories agree. Yet the
drawing has lost an input to the pair. A page check which asks the
writer whether this input was a literal cannot discover the loss.

This text qualifies [membership](1-membership.md) through
[printing](15-printing.md). Use [S and R](source-and-arrival.md)
at the two ends, and the [excerpt rule](15-excerpts.md) for
author requests. In particular the multiplicities below are those
of the unabridged judgment, before the author projection. Write H
for the history obtained from the typed program and J for the one
observed in the compiler's instructions. A successful comparison
requires H = J before projection. The obligations for reading the
page back start with J.

## A · Identity before transfer

The compiler is one witness, even if asked twice. Use its resolution,
typed expressions, definitions, place types, Copy and drop queries,
ordinary edges, borrow facts, source map and tokenization as premises.
Require one declaration correspondence as in [A](3-instructions.md).
Then a named operand has a determined origin even for two values
with identical representations. A public type carries its identity
through every enclosing type constructor. Comparing the printed word
alone would lose this property.

For a primitive, [the source reader](../src/steps/written.rs)
matches the typed syntax's type constructor and width.
[The instruction reader](../src/steps/lowered.rs) compares a
local's interned type to the compiler's primitive types. For `String`
it checks the identity and arguments of the actual ADT. For `&str`
it checks the reference and its referent. It builds the variants
directly, including unit, without the writer's shorthand constants.
The declaration and result comparison requires equality of these
variants. Copy and drop behavior alone cannot distinguish `()` from
`bool`, or `&str` from `&String`.

For a whole value [the written walk](../src/steps/whole.rs) builds
a graph. [The MIR walk](../src/steps/lowered/types.rs) instead forms
clauses over the types encountered starting with actual declarations,
operands and destinations. Follow **all** fields and public type
parameters. Each variant gives a clause whose premises are its field
types. Tuples have one clause, Box requires its element, and primitives,
String, Vec and Option have a base case. The last two have an empty
choice even when their parameter is still under examination.

Close by substitution starting from no witnesses. A clause that fires
builds a finite tree by induction on the firing order. Conversely every
finite tree has finite height, and induction on its height puts its
type in the closure. A full pass either adds a type or establishes the
fixed point. Require every visited type, including a field of an
unchosen alternative. In particular a cycle with only a Box cut and
no finite base fails. The graph budget counts distinct types and
their variant and field entries in discovery order. This is the same
finite-value criterion as the [source argument](13-wholes.md).

The instruction walk reads arguments, allocator, variant index and
spelling from compiler identities. It separately checks transfer and
destruction in the analysis environment, including on declarations
which never move. An actual named Copy or Move and the retained drops
supply further evidence wherever present. A supplied value can move
without needing destruction. No triangle follows just from a move.

**Which X?** Paths can coincide under blocks. The file indexes local
definitions by printed path across the crate. For a repeated path append
the declaration's original line, and on a shared line the one-based
UTF-16 column as well. Thus even [a single occurrence](15/type_names.rs)
of either X identifies the intended definition. The second
[census](../src/steps/audit/listing/names.rs) starts from local
definition IDs and checks the index against source addresses. Require
the distinguishing address to be available. Nested type spellings
preserve the distinction by substitution. The same source coordinate
rule separates [function notices](15/notice_names.rs).

[Invocation recognition](../src/steps/lowered/invocation.rs) reads the
resolved macro, call site, delimiters and input from the compiler
rather than accepting the expansion class from H. A successful match
still requires the corresponding ordinary instructions. For an older
edition rustc can insert a marker for a future change in drop order.
The pinned facts interface cannot always consume that marker. Inspect
promoted MIR before the borrow query consumes it, use ordinary rustc
checking on the affected root and withhold the corresponding drawing.
This is also the last point at which the reader can examine that
instruction. For a proposed exclusion it inspects the actual
statement, requiring `BackwardIncompatibleDropHint` with reason
`Edition2024`. Retain its body and span. At publication require
the same type-check root and both reported sites at the observed
source position. A storage end at the same brace supplies no such
witness. This establishes no claim about the new drop order in that
function.

## B and C · What can remain live?

The [insertion](2-values.md) and [loan](10-shared.md) arguments apply
to the original program. In particular removing a column from the
page cannot release a loan. A shared reference argument can itself
be a copy. The [contract](../src/steps/audit/contract.rs) follows
the supplying occurrences of **each** argument to the original loan,
including all formatting inputs. By induction on those earlier
occurrences this accounts for every retained receipt. Two operands
can require the same loan. A set of final names alone would not
prove that both were supplied. Keep the original insertion answers,
including future demands. The excerpt proof closes the set of
surviving explanations under all such references.

## D and E · When is silence justified?

Charge a producer at its consumer. The unique-use lemma of
[delivery](delivery-proof.md) gives a partial injection from input
positions to supplying events. A remaining event has to match an
explicit unused, returned, dropped or silent case. Determine the
public transfer from the checked type. Recover a discarded type from
its producer and the exit of a binding from its last installation
and actual close. Count each fact on a joined sign before quotienting
by physical position. A call passing a whole result directly to
another call therefore has a debt even if there is no new column.
The consumer and type distinguish that case from a silent scalar
argument. The [construction check](../src/steps/audit/contract/construction.rs)
does the same for each written field ordinal.

**Which field?** In [pair](15/field_words.rs), `a` and `_a` have
the same type. Both inputs are copies. A permutation of *names*
can preserve all transfers and even the positions in MIR. So the
proof has three separate obligations.

1. The typed walk takes the position from type checking and the
   spelling from the selected text. Replay takes the variant and
   positional operands from the aggregate instruction. Resolve
   each written symbol in that variant to find the operand. Replay
   uses rustc's own source file, relative positions and line index
   for the actual ranges and spellings.
2. The [page reader](../src/steps/audit/listing/fields.rs) recovers
   the constructor from the span of the HIR expression. For a
   record take the resolved variant of the typed expression and
   each field's resolved position. At this position require the
   definition's symbol, then the exact spelling at the identifier
   span in the selected file. The two tests differ for a raw name
   or decomposed accent. For positional arguments require their
   order and absence of labels. Require the full input range in
   either case, even for an input which may be silent.
3. Each calculation must have its whole expression with its own
   operator. Match distinct producers to distinct full spans.
   Thus in `(x+2,)` neither the operand `2` nor a second
   calculation can substitute for `x+2`. The input check and the
   producer check are separate. Keeping the correct enclosing
   range while shortening just the underline also fails.

These checks precede projection and use the compiler source map
to recover occurrences. The reader gets caption words from the
audited bytes at those occurrences. In particular a helper that
loses an underscore in the writer cannot change the expected
spelling of a field or a callee.

A constant MIR operand establishes neither silence nor a source link.
For a field, [read the tokens](../src/steps/audit/contract/literals.rs)
of the **whole** expression and of the immediate value. Within the
admitted grammar a grouped literal, signed literal or unit has just
that token form after removing trivia and enclosing pairs. Require
agreement in kind and extent. A block around the same constant has
strictly larger extent, an assignment has an effect, and both owe
a contribution. Record this result once for the contract and its
track calculation. For a literal returned to the caller use the MIR
operand span to recover the token interval including its sign. See
[the examples](15/immediates.rs). These rules do not use the
writer's exemption or its choice of link.

For D1 the writer has a constructor for each of the cases above.
For D2 the [sentence reader](../src/steps/audit/speech.rs) consumes
the actual text according to the independently required fact. Its
arguments determine the subject and object in order, names, article,
verb, polarity, antecedent, type, reason and dates. Every alternative
must exhaust the text. Likewise read each grouped notice. Equality
with another call to the writer could establish none of these facts.
The meaning of the vocabulary remains a premise. A heading classifies
ordinary transfer by type. Permission at a particular insertion is
the claim of the line at that break.

## F · Counting refusals and reading the result

[Inventory](../src/steps/audit/listing.rs) checks coverage before
drawing. For a specific syntactic notice require a witness of that
form at the reported place. For size, [recount](../src/steps/audit/listing/cost.rs)
the busiest row by visiting the finished expression tree with its
operand contexts, the body dimensions and uses by visiting MIR, and
type bounds from the compiler types at source witnesses. A positive
history with a page limit is still a positive history.

There are two further comparisons at [publication](../src/steps/audit/capacity.rs).
Charge one per event, one per answer in each gap and one per demand
in that answer. In ascending cost and definition order reserve up to
65,536 units locally or 16,384 on a bounded stream. Saturate on
overflow. An excess carries the actual attempted sum. This catches
the many small columns whose joint cost grows quadratically.

The reservation counts answers in J. Check it without replaying
the allocation loop. From H count the active bindings at each cut,
require exactly that many answers, and add their demands and the
event count. Remove whole functions omitted by the author before
either computation. Let K be the kept functions, D the ones
refused this budget and S the sum for K. Require S to fit, every
rank in K to precede every rank in D and, for each d in D,
S plus the charge for d to equal the recorded attempted sum and
to exceed the limit. These conditions are necessary because after
the first failure all later charges are at least as large. They
are sufficient because nonnegative charges make every prefix of K
fit, and no element of D can follow K. The greatest admitted rank
and a scan of the refusals suffice.

Independently measure the entire audited JSON record including LF
against the transport bound, 4 MiB in the playground. On excess try
removing complete nonempty drawings in descending measured group
size with ties broken by decreasing definition index. In the writer
take the increase in the byte count across each group, both tags
included. Omit a group exactly when nothing was written between
those tags. In the reader visit each group of the finished XML in
source order. For each node with children take its byte range,
including both tags. Require equal lists of sizes and owners even
on a page that fits. Sort the writer's list. Check the prefix against
the reader's list in its original order. In [page_order](15/page_order.rs)
the larger drawing comes first. Rounding both lengths to KiB gives a
tie and would reverse the first omission. For each trial check
that the removed groups form a prefix by comparing their smallest
rank with the greatest remaining one. Require the count, the
original byte count and the unchanged work refusals. Each
trial rebuilds and rereads **both** panels and the notices. A fitting
trial witnesses its own length. Shrinking an interval with a failing
and a fitting endpoint terminates without requiring monotone sizes.
There is no optimality claim. If even the listing and notices cannot
be sent, report a size failure.

Apply [the inverse placement argument](delivery-proof.md) to the
surviving obligations with their original dates on the complete
sequence of source rows. This proves the required multiplicities after the
[projection](15-excerpts.md). A function with an empty set of marks
can still have a checked record. Counting records is not a count of
visible columns.

## What is still common?

The general recognition of source membership, including checks
for erased syntax, is trusted. A generic refusal asserts only
that the source reader declined a body. There is no second
implementation of its whole negative judgment. A generic refusal
is no proof that Rust itself forbids a function. Specific notices,
charged limits and the three witnesses above have the additional
checks just described. The admitted grammar, compiler interface,
compiler source positions and tokens, history and evidence types,
budget policy, vocabulary and fixed painting conventions remain
premises. Equality cannot prove the suitability of a chosen
insertion, the meaning of a sentence to a novice or the behavior of
a browser. The edit experiments and host checks supply evidence in
these places. S and R state the conditions under which that evidence
applies.
