# The two dots of one assignment

In [choose](36/which_write.rs) the move of `a` and the replacement
of `book` have the same two links. Between the two dots `a` has
moved and `old` still works. In [maybe](68/changed_base.rs)
the return to `a` and the arrow back to `a` have the same height.
Only one visit owes the arrow. Neither the links nor the height
give the identity or extent of an act.

## Statement

Take the functions and bounds of [68](68-receipts.md) on edition
2024. Use [19-rows](19-rows.md) for dates and [19-hide](19-hide.md)
for omissions. With those rules the construction and inverse of
[68-picture](68-picture.md) give the joint page of [90](90-joined.md).
In particular every loss can be read at the act causing it, even
when a separate receipt and its supplier have identical links.
A through C and the comparison of histories in D1 use the whole
file. The dated operations, including completion of an inspection,
are checked before drawing.

## D2 and E · Decide once per written transfer

Take a producer at position `i` and its named destination at `j`
in the [table](68-table.md). A column has state on both sides of
a contact. One horizontal transfer gives both columns one height.
Separate them if their required rows differ. Also separate the
[handoff across a close](17-reborrows.md) and the [pointer
copy](18-dereference.md) with coincident stars or an intervening
release. In these last cases two tracks on the same row may be
necessary. Decide on the producer's whole domain. In particular
one visit requiring a return between the two contacts suffices.

For a separated transfer put one contact at each position. Charge
the move or borrow at `i` and the installation with any replacing
drop at `j`. A conflict at the first cuts the stroke there. A
conflict with the drop or write cuts it at the second. These are
the same dependencies used before shortening, with the two
positions now required to stay distinct. Removing an equality of
heights adds no precedence edge. Source order on a visit puts
the supplying row at or before the receiving row. Thus the
ordered construction still has room for both under its track
bound. The common order of simultaneous returns and the support
of each dot and arrow are unchanged.

Two cases use only one of the two columns. A sign or diamond
giving a result has no continuing state to change. It can name the
supplier beside the receiving dot. Its earlier inputs and their
dates stay where they were. Conversely the arm supplying a
reference can precede a common reborrow. Give the transfer the
row of the arm. Keep the later operation and its demands in the
history. The destination cannot be used between the two by
virtue of that arrow. The [edit](51-answers.md) and
[stroke](90-joined.md) arguments apply separately.

## F · Recover the right act

In each visit reconstruct the consumer of each operand from
the checked actions. Follow the columns in order. A common
transfer has one supplier key. For separate marks the supplier
keeps that key and the receipt uses the target with its own
role, even if the first of its links goes back to the supplier.
There is one written target per such write and a single visit
cannot repeat it in this language. A stroke changing on another
column can therefore cite only the responsible contact. For
[the write through a pointer](94/replace_a_book.rs) the old
object goes before the saved value arrives at the second dot.

This also fixes the reverse question. The final demand for
an old receipt can promise a new value. In
[choose](69/later_receipt.rs) the link is on L4. L5 borrows
`b`. The new value arrives on L6. In the backwards sweep of
[68](68-receipts.md#f--reading-the-next-value) collect the
pair of target and installation date. A single named promise
requires agreement on both. The independent forwards search
takes the end of the checked right operand. The installed
test pairs two contacts by their links, requires the same
visits on them and follows the issue at the earlier contact.
The [close of a local](69/two_acts.rs) can share its dot with
either contact. Read the items in order, using the links of
each. The receiving contact is lower, except that a transfer
across a brace on a single row can fit on one track. In this
case the distinct columns, the order of the two event numbers
and the brace after the operand identify the transfer. Thus a
later edit using the new pointer charges its actual supplier
even when there was no arrow.

In particular the [installed reader](../../rustviz-lib/tests/common/page/dates.rs)
can decide between one stop and two without consulting the
coordinates it is testing. On a branching page a separate receipt
has its own `StoreAt` with the same two links. Locate the target
and its whole right operand in the syntax. If the operand itself
is a choice, a supplier linked directly to the assignment token
still belongs to its own arm. An address selected in that arm
needs no waiting column. See [first_pointer](31/first_pointer.rs).
A result using a waiting column links the choice keyword instead.
For an ordinary single transfer into an assignment use the
delivery row, including for a call result. In
[the swap test](../../rustviz-lib/tests/delivery.rs), moving just
the outer parenthesis down a row changes the receiving date in
both cases. With two stops the supply keeps its earlier date.

An end can identify a name and still need a second position.
In [choose](69/whole_initializer.rs) the declaration is on L2.
The last use of the new reference is rustc's inspection at
the end of the initializer, on L6. In `later` the last use
of the pointer is a store. Its identifying name and the end
of its right side again occupy different rows.

**Endpoint lemma.** For an inspection take the input span of
the write supplying that receipt. For the last write itself,
including a write through a pointer, take its own right span.
For the [copy of an indexed element](79-joined.md) the loan
is needed up to the bracket. There is no subsequent inspection
of a reference. Take the subscript span in this case.
The block order check identifies the write, checks the complete
span against the operand and requires the final row of that
span for the act in question. In particular an inspection can
follow an earlier delivery in an arm. The last token in the
span is unique by lexical partition. Keep its part on that row
if the named link ends earlier. Do this on each visit before
taking unions for strokes, answers and reservation readers, or
concatenating lists of payments. The link can coincide with an
issue already present. It cannot repeat the anchor, by the
difference of rows. Thus the rule for splitting a payment list
still applies.

An endpoint identifies a role as well as a token. For
example, the brace on L6 of [choose](69/whole_initializer.rs)
closes the second arm and ends the initializer. Only the
second arm can pay a local destruction at that brace. Every
visit inspects the new reference there. In the second use
of the token, follow the supplying write to the end of the
whole right operand. Classifying that link by the smallest
block containing its last byte would lose the first arm.

There are two more applications of this rule.

* A promise of the next receipt has its own write. All
  continuations must agree on the end byte as well as the
  name and date. Keep the final token immediately before
  the assignment link if they are on different rows.
* The pointer used by `*(p)` is an operand too. Take the
  end of the ungrouped dereference on the source side and
  that of its base on the instruction side. The former
  starts at the star and the latter immediately inside
  that unary expression. Both end at the same token.
  The check of occurrences compares this exclusive byte
  even if the source row alone agrees. Parentheses around
  `*p` belong to neither extent. See the two closing
  delimiters on L46 and L47 of
  [last_write](18/last_write.rs).

The listing and the inverse grid index token boundaries during
their respective lexical scans. The latter recovers the operand
from the checked demand, verifies its last boundary and compares
the actual links after conversion to browser columns. Each index
costs one offset per token. Repeated inquiries cost a binary
search apiece. The installed reader independently checks the
end byte of each such payment against the syntax, including
when the question, date and both ends of the arrow all agree
on a different highlight.

Use the marked date of each change before gathering equal
reasons. A formatting borrow grouped at the end of a call names
that end. Its operand link can precede it. A past conflict gives
no present holder. Finally, omission replaces a whole interval
of definitions with one caption carrying no mark. No position
of a retained visit lies on a row in that interval. The caption
affects vertical spacing but leaves every retained source
coordinate, ordering and incidence intact.
