# How long does trim need the String?

Follow the dashed arrow from line in [trimmed](52/trimmed.rs).
The call returns on line 5. Moving the String on 7 works because
the last use of word was the print on 6. Try moving the print
below the move. The arrow into trim explains why that fails.

In [length](52/length.rs), the result of trim goes straight into
len. There is no new name to follow. Hover over the arrow between
the two calls on line 9, then the arrow back to s. The last use of the
slice is the call of len. Printing the number makes no further
use of the String.

## A · Which operations occurred?

**Both calls take a shared str.** The [source check](../src/steps/written/borrowing.rs)
resolves the method or the path. Require the external diagnostic
item `str_trim` for trim or the inherent method of str for len.
Reject additional operands. The [instruction check](../src/steps/lowered/borrowing.rs)
requires a call on the primitive str type, no type arguments,
one shared str operand and its matching formal. For len both
the declared and actual result are usize. For trim both are
shared references to str and the declared input and result
have the same lifetime. A [different trim](52/other_trim.rs)
can return a literal. Its caller moves the Book before printing.
The local signature rule of [39](39-methods.md) applies there.

**A named String contributes exactly one new issue.** In dot
notation the adjustments are its overloaded shared dereference
and a shared borrow of the resulting str. Taking the address
for the dereference borrows the named owner. Apply the
[conversion check](34-coercions.md) to that operand. The MIR
contains the borrow of the String, the Deref call, a reborrow
through its result and the written method call. The last
reborrow copies a shared address. It adds a region edge and
no issue in the BorrowSet. Require the same source occurrence,
the scratch holding the conversion and the region edges at
their actual instructions.

**A shared receiver keeps its supplier.** Compare text and saved
in [trim_receivers](52/trim_receivers.rs). In text the built-in
dereference and shared reborrow supply the parameter's value.
In saved there is also a String conversion. A written path call
uses the same checked argument grammar. Follow a previous call
through its scratch and any shared reborrow. Follow a literal
through its constant operand or temporary. Neither the immediate
constant nor a reborrow through a shared address creates a loan
of a local binding.

## B and C · Which later uses matter?

**Each trim propagates exactly the requirements of position zero.**
The [call proof](../src/steps/replay/loans/calls.rs) checks each
actual edge and the output edge on this application. The single
bound lifetime reaches itself and has no path to static. The
[requirement rule](31-bounds.md) selects that operand even when
it has no local issues. A use of the result therefore requires
all the issues of its supplier. A use of the usize does not.
In check the same issue survives as_str and two calls to trim.
[Try a mutable borrow](trim.rs) just before line 13 and just
after it. The former conflicts with the borrow on 12. The latter
is allowed. After push the earlier reference can no longer
be used.

**The result waits for the receiving call.** Use the [holder
interval](44-holders.md) of that operand up to completion of
len. An installed result instead has the uses of that receipt,
including its inspection. A formatting address of a reference
keeps both its own issue and the issues of that receipt. Thus
the two dates in the examples follow from the existing maximum
over holders. No new statement margin is introduced between
a call and the method it supplies.

## D through F · What can the page say?

The [page reader](../src/steps/audit/witnesses.rs) identifies
the resolved trim independently at the terminator, recomputes
the required positions from the lifetime relation and checks
the conversion on the incoming operand. It makes the usual
statement about what a use of the result keeps borrowed.
The stronger claim for [String::as_str](38-views.md) stays
specific to that operation. The [paired changes](../src/steps/audit/tests.rs)
remove a requirement, add that stronger claim, or omit the
saved result. Each must prevent publication even if both readings
agree. The [arrow and ƒ checks](page.rs) distinguish the links
to s, trim and len. Apply [delivery](delivery-proof.md) unchanged.

The previous limits still apply, including the rules for
[choices](51-joined.md). This step does not add a general
temporary String receiver, a range subscript, a mutable result
or a choice between two references.
