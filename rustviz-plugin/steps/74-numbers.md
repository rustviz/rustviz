# 74 · A position in a product

At [send](positions/parcel.rs) the move of the street
and the loan of the city have the same first step,
`address`, and distinct second steps, `0` and `1`.
At [relay](positions/labels_by_number.rs) the second
step `0` is a declaration in `Label`. In the first
program that step has no declaration.

## Domain

Extend the [field rule](74-paths.md) at every step.
For a tuple `(T₀, …, Tₙ₋₁)` use the decimal position `j`
for `0 ≤ j < n`, with type `Tⱼ`. For a tuple struct use
the field declaration at `j` with its visibility and
instantiated type. Keep the earlier packed exception
and the condition on adjustments at the root. Admit a
local tuple struct as the implementing type under the
same restrictions as a named struct. An ordinary tuple
cannot supply a local inherent method.

Keep the previous bounds on words and on the expanded
list for each binding. Each charge at a number uses the
length of its decimal spelling. Count invisible members
as well. Neither a field name nor an index seen under
one parent can name a path without that parent.

## A to C · Why the old proofs apply

The new cases of the projection judgment are functional.
At a fixed path the type of the parent is fixed. Therefore
the table of indices at that parent fixes the visibility,
element type and declaration if there is one. The empty
path is still the root. In declaration order, the entries
below a path still form one interval. A second occurrence
of a tuple type at a different path contributes its own
interval. For example `c.0.0` and `c.1.0` in
[colors](positions/corners.rs) have disjoint intervals.

Applying the subtree operations of 74 proves A by induction.
A write to one member preserves all receipts outside that
interval. Only ancestors can change completeness outside it.
Even when all leaves of `book.0` move, the proper ancestor
needed by a subsequent store is present in
[separate](positions/numbers_owed.rs). In `whole` the move
of `book.0` itself takes that ancestor. The order of required
drops of a tuple is increasing position, recursively. It is
therefore still the order of the surviving leaves. The hidden
second component of `Entry` in [first](positions/number_limits.rs)
is in this list.

The distinguishing pair of steps at the first unequal
position selects disjoint places. Prefixes overlap.
Visibility for an edit is conjunctive along the path.
All the hypotheses for the overlap, parent installation
and subsequent demand tests of 74 therefore hold for the
new words. In particular `attach` allows the assignment
beside a live borrow of the city. The same test works
through the original reference at `forward`, with its
permissions checked at every reborrow. This gives B and C.

## D and E · Two enumerations

From the typed source walk each level in declaration
order, pushing the continuation of a parent before the
child. Append a component with its full path. On the
instruction side enumerate breadth first from the root
type and sort lexicographically by the index sequence.
Every nonempty path has exactly one predecessor and a
unique last index there, so these give the same list,
including the case of no components. The two running
costs can reach the bound in different orders. All costs
are positive, hence both accept exactly when the sum
fits. The published count at a refusal follows the
source order.

Read the field indices and projection types from the
instructions for each use. A tuple index must have no
declaration, a tuple struct index must have the precise
one in that parent. Check the whole prefix even for
a copy at the last position. A wrong ancestor can have
the very same type, visible spelling and last index.
The inventory reconstructed by the page reader repeats
the enumeration from the declarations and tuple types.
The entire path is the key in each of the existing
questions and payments. Each maximal operand has its
original role, so there is no additional obligation for
the read of a prefix or of an integer literal.

## F · Where are the two digits?

In `c.1.0` the written instruction through the typed tree
contains the two field identifiers `1` and `0`. In the
source listing the lexer can supply one literal `1.0`.
For this purpose refine the token sequence as follows.
Count consecutive dots across spaces and comments. After
exactly one dot, read a nonempty decimal word, optionally
followed by a dot and a possibly empty decimal word, in a
single literal token. Reclassify each nonempty word as an
identifier and retain the intervening dot if present. An
empty suffix leaves one dot before the next token.

The bytes partition the original literal, since each digit
and the dot take one byte. Thus all subsequent offsets are
unchanged. An induction on a path gives the same partition
as the compiler's `parse_dot_suffix_expr` on the pin. Its
integer case takes the word. Its two decimal cases take
one word and leave a dot, or take both words. In particular
`c.0. 1` and `c.0.1` both supply identifiers. In a grouping
`(c.0).1` the parentheses delimit tokens and the count
starts afresh. In the operand grammar no numeric value
begins after exactly one such dot. The two dots of a
range preceding a literal prevent its division. No
token inside a comment or a string can take part.

Use the refined tokens in the formatting envelope, when
locating the projections of an instruction, and when
colouring the listing. The typed occurrence check still
requires the exact byte ranges of *both* selectors from
the compiler and a step at each position. Giving the
second mark the entire literal or omitting the first
therefore fails even if both colourings agree.

The ordinary grouping and clearance tests now use these
names at each occurrence. [An index of two digits](positions/corners.rs)
is one label and one selectable token. The lack of a
declaration for a tuple position introduces no ambiguous
link. The owner, all earlier steps and this position
identify exactly one component.

In [issue 1804](../tests/rv3_issues/1804_rest_needs_no_drop_nested.rs)
the String moves from `t.0.0`. Reading a break below it requires
both its missing-child links and the refusal to use `t` as a
whole. At the closing brace `t.0.1` and `t.1` are still present.
Both are bools. Check a separate triangle for `_s` and none for
`t`. The second function in that file also needs a branch.
