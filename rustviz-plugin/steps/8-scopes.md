# Which x owns the value here?

**Each numbered column follows one declaration through its own closing
brace, even while a different declaration is selected by the same name.**

In [names](8/names.rs), x₁ holds its String throughout lines 6–9.
It becomes usable by that name again after the brace on line 10.
In `written`, the first move goes from x₁ into x₃ and the next from x₃
into x₂. The subscript counts the declarations of one name in the
function, including parameters and disjoint blocks, in the order of
their tokens. A name used for just one declaration has no subscript.

## Identity and visibility

[The source reader](../src/steps/written.rs) reserves a slot at the
declaration token. It pushes the slot onto the stack for that name
only after the initializer, and pops each block's declarations in
reverse order. At each use, the top slot must match rustc's resolved
binding. [The instruction reader](../src/steps/lowered.rs) obtains
distinct locals and disjoint declaration tokens from debug information.
Sort these tokens and require pointwise agreement on span, symbol,
type and mutability, with argument positions checked separately.
This gives the bijection formerly obtained from distinct spellings.

A slot is active after the end of its declaring statement and before
the end of its own block. A parameter starts active. Entering a child
preserves the active set. Completing a declaration adds just its slot.
Leaving removes exactly that frame's declarations. Hence the intervals
in [the compiler outline](../src/steps/replay/outline.rs) describe the
same set as the [interpreter](../src/steps/values.rs) at every cut.
Among active slots of one name the last written wins. An initializer
can contain later tokens, but its inner bindings have already ended
when its recipient enters. This also explains why an active set can
have holes.

The [gap answers](../src/steps/replay/questions.rs) keep the receipt
or the loss even while the slot is hidden. All permissions by that name
are then false. On restoration the ordinary questions apply to the
same identity and its own future uses. In the checked trace, a gap with
holes gives the slot numbers in `active`, parallel to `slots`. A hidden
answer names the selected slot in `hidden_by`. Repeated keys in
`lowered.Ok.roots` carry the declaration's byte offset after `@`.

## When the receipt precedes the close

In [tails](8/tails.rs), y receives x on line 8 before c and b drop
on lines 9 and 10. In [operands](8/operands.rs), the first operand
retains the old x while the next operand refills x. The replacement
on line 13 drops just that refill. On line 17 the inner c drops before
the discarded operand. These orders follow from the destination passed
into a block.

* A simple initializer or a function result passes the receiving place
  down through successive tails. The innermost result fills that place
  before local destruction. The recipient of a let is still absent from
  lookup until the statement ends.
* An operand or a discarded expression carries one pending result out.
  Its producing action keeps its own row. The consuming operation must
  wait for the closing brace. A named unit keeps its copy at the read.
  An anonymous unit from a block stands at the brace. A nonunit literal
  supplied by a block stands at the literal.
* Each block closes only its own slots and destroys the surviving
  Strings in reverse declaration order. Parameters belong to the
  outermost frame. This proves the ownership invariant by induction,
  using the [leaf and call cases](2-values.md) for the other expressions.

The pinned compiler implements these cases in `rustc_mir_build`, in
`builder/block.rs`, `builder/matches/mod.rs`, `builder/expr/stmt.rs` and
`builder/scope.rs`. The [replay](../src/steps/replay/mod.rs) follows the
real reads, scratch operands, writes and retained drops. The outline
associates each assignment with the resolved left side and the end
of the expression. A simple initializer follows its tails to the actual
delivery boundary. On equal ends the innermost store comes first.

An operand's token, the end of a call, the receiving boundary, a
statement end and a scope exit are distinct kinds of byte positions.
The leaf cases are ordered by construction. Argument subintervals
follow one another, the call follows its arguments, and the closes
follow the delivered tail. Thus the positions are nondecreasing, with
instruction order breaking ties. The check requires that order.
A close uses the byte of its brace. A [calculation](9-operators.md)
ending with that block uses the position just past the brace, even
when they share a row.
A gap lies between immediate items of exactly one block. Partition
the instruction list at the preceding item's end, or just inside the
opening brace. For a direct unit tail an edit can add a semicolon,
so its final gap follows evaluation and precedes outward delivery.
A child block used as a tail has already closed at the parent's gap.

In [end](8/end.rs) and [final_return](18/final_return.rs), only
a direct final `return e` in the function body has a special rule.
The last item can be a statement ending in a semicolon or the
entire tail, including any enclosing parentheses. The source
reader inspects the last statement only if the tail is absent.
The replay takes the operand of a return only at that same outer
boundary. Date the result as a delivery of e in its own right.
Preserve the whole enclosing item for the break *before* it. No
later gap in that body is reachable even when e has type unit.
A block inside e still has its own gaps. Only this outer block
may coerce never to its result, and no instruction may mention
the anonymous never destination.

## What the page must show

The [drawing](../src/steps/page/describe.rs) dates each closing group
immediately after the corresponding drops, before the next event.
Even with no drop it separates two function signs. On equal cuts the
[page reader](../src/steps/audit/tracks.rs) orders closes by brace
position. Lines 51 and 60 of [arrivals](19/arrivals.rs) put the
close between the two transfers and after both, respectively.

A full hidden slot has round dots. Missing and moved ones retain short
dashes. At insertion intervals their hovers link both declarations. The [caption reader](../src/steps/audit/captions.rs)
also checks the first name and the two names after “here” directly
against the declarations, even if the vocabulary changes.
Split a row into parts at the [same-row edits](19-strokes.md).
A terminator belongs to the part immediately before the edit at
that terminator, if any. For each new declaration, hide the previous winner
from the bottom of the part containing the semicolon to the top of the part
containing the closing brace, or until its own end if both close together.
These intervals cannot overlap
for the same prior winner, since each later declaration hides the
then-current winner. Containing declarations begin only after their
initializers. The [independent check](../src/steps/audit/marks.rs)
takes the union of all later active declarations of that spelling.
The union covers exactly the same breaks. For a part with a change, subtract all intervals ending there before counting those that begin there. Ignore intervals confined to the part in both counts but keep the part. If any interval spans the part, the old name stays hidden.
Otherwise it changes hands there, even if only temporarily. Indeed,
lexical intervals nest or are disjoint. A covering interval that ends
and one that starts in the same part cannot overlap unless one contains
the other. This gives the same two [stops](delivery-proof.md) as
the previous winner rule. See `prices` and `twice` in
[stops](15/stops.rs). Intersect this mask with
the dot states and gap endpoints to check every stroke. Every insertion has an unfaded stroke with an answer. Every intervening stroke has its own fact. A [scope hover](4-page.md) on a
faded stroke can explain where the binding begins. The [edit test](../../rustviz-lib/tests/common/page.rs)
requires every hidden link to end at a selected declaration and probes
that declaration with its original source token.

This covers plain blocks. A label, an unsafe or const block, a nested
or early return, and a block immediately on the right of assignment
remain outside. In that assignment the old String can drop after inner
locals while the supplying move occurs before them. The shared row for
the move and replacement would give the wrong order.
