# Two holders of one borrow

In [copies](44/two_holders.rs), p and q keep the same borrow
of b alive before the copy to a. Before the copy to c only q
does. In [wait](44/waiting_pair.rs) find the two occurrences of
p in the call. Both have been saved by the time execution enters
the last argument. In later, p itself is still needed afterwards.

The earlier check compared the set of live issues against rustc
and the words on the page against the two histories. Removing one
holder from both histories could leave that set unchanged.
Similarly, moving the last use and adjusting the intervening gap
could leave the words consistent. Both the date and the subject
of a release need an independent check.

## Where did the reference come from?

**A named receipt has one supplier.** The [instruction record](../src/steps/replay/loans/pointers.rs)
keeps the actual local on the right of a copy or reborrow.
Read the single definitions on the ordinary path in order.
The base cases are an input slot, a literal, the instruction
that issues a borrow, and the particular call returning a reference.
A copy, a private reborrow or an implicit slice conversion takes
the supplier already found for its input. That input is earlier,
so induction gives one answer for every definition, including
private temporaries. A read from a name also starts a separate
operand at that instruction. Require the recorded receipt at
the destination and the recorded operand at each formal position.

Compare first and second in [views](44/two_views.rs). The incoming
pointers and the literal all require zero local loans. The two
calls to as_str also require zero. The result assigned to copy
still comes from the first call.

## Which holders matter at the break?

**A name holds a required loan at the break exactly when it
has received the reference and a use of it still lies ahead.** References in
this class have at most one receipt per binding. The [access check](../src/steps/replay/loans/relations.rs)
compares the compiler’s `var_used_at` and definitions against a
MIR visit. Keep the last use on this path, including a let
inspection with its type ascription. With no later use the
installation itself is the final demand. A borrow passed through
formatting goes on through the [record and the print](12-formatting.md).
An evaluated argument holds its issues from its own occurrence
until the call consumes it.

The [reader](../src/steps/audit/witnesses/holders.rs) enumerates
the line starts in whitespace between compiled statements. Count
the public operations through the preceding boundary. A holder
with first and last event i and j contributes at a cut k exactly
when `i < k <= j`. Each contribution consists of both the issue
and the particular name or operand. The borrowed place in
rustc’s BorrowSet identifies the owner. For [an unnamed
String](42-temporary.md) follow the clone and its drop instead. Group by owner and compare
the entire ordered list. Thus copying p can add a holder without
adding an issue. [Read](44/holder_result.rs) follows two separate
conversions, one issue carried by both operands and the later
copy of the result.

## What ends the borrow?

**Its last use must account for the exact edge where rustc
stops requiring it.** Take the latest demand among all holders
of the issue. On one instruction a destination can receive the
result just after a call consumes its inputs. Take the last
public operation there. When several operands end together,
choose the last evaluated one as representative and keep all
the links. Check the issue, event and holder, then both the
instruction and its ordinary successor against the
[transition in rustc’s loan set](../src/steps/replay/loans.rs).

**The date follows the operation.** For a call, locate the last
byte of its expression in the compiler’s file. The source line of
that byte is the completion line, even if a surrounding block
keeps the unit result until later. For a simple receipt use the
supplying identifier or the end of the supplying call. A final
inspection of a block initializer follows its closing brace. In
wait the two saved arguments were read on line 11. Neither
reading ends the borrow. The call finishes on line 13.

The [tests](../src/steps/audit/tests.rs) make the same alteration
in both histories and separately change either side of a compiler
edge. The [edits](witnesses.rs) and [link checks](page.rs)
use those same four programs. The argument uses the [call requirements](40-witnesses.md)
and the existing correspondence between operations and MIR.
It covers straight visits with single definitions of reference
locals. There is no rule here for a second value of a reference
binding or for choosing between incoming references at a join.
