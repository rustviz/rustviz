# On which line does this borrow end?

[Step 122](122-dates.md) applies this rule to the short connectors
and rails as well. It also distinguishes the end of a pointer’s
scope from the last demand for a result obtained through it.

In [braces](119/entrance_rows.rs) the test is on L7. On one way
`r` will never be needed again. Its borrow ends on entry to the
block on L8, before the call on L9. On the other way the print on
L11 needs the borrow. Before the choice, the line for `a` says
“This borrow ends on L8 or L11.”

## From the selected arm to the printed number

[Step 117](117-tests.md) deals with the read in the test.
[The loan check](../src/steps/audit/witnesses/holders.rs) and the
[check of compiler edges](../src/steps/audit/witnesses.rs) decide
which incoming needs disappear on selection. The order of an
entrance relative to other operations still uses the cut in the
event sequence and the end byte of the test. Two dates on the
same line can represent different points in that order.

For the number to print,
[`Fork::entrance_row`](../src/steps/history.rs) takes the first
line of the selected body. An implicit bypass has no body and
takes the last line of the test. The end, route descriptions,
grouped dates and checks of the claims use that one answer.

**An independent check runs on every arm.** A linked label can be
several lines away from the date. The [arm reader](../src/steps/audit/contract/arms.rs)
uses its byte interval and the text of the listing. Ignore spaces
and comments. The following table gives the token to locate.

| Selection | Underlined label | Token giving the date |
| --- | --- | --- |
| Then | Opening brace | First token after the complete test |
| Then of `if let` | Pattern | First token after the complete subject |
| Else | `else` | First token after `else`, including the `if` of an `else if` |
| Match arm | Pattern | First token after `=>`, including any opening grouping or brace |
| Bypass | `if` | Last code token before the then block, including any closing grouping |

For an arm with a body require that first byte to begin its span.
For a bypass require that last token to complete the test. Look up
the byte in the line starts that the [listing check](../src/steps/audit/listing.rs)
recounts from newlines in the file. Compare the result with the
number above. This check uses the previously verified expression,
pattern and separator boundaries. It never reads either span’s line
numbers to calculate its answer.

The [table test](../src/steps/audit/tests/paths.rs) gives the
answers by hand, including two releases on different arms of a
three-way match. It checks the owner, every individual entrance
and the combined hover. It also changes each proposed date while
leaving all bytes in place. The [library test](../../rustviz-lib/tests/common/page/dates.rs)
uses a separate parse by syn for the dates on the release marks.
For `(0) =>` the pattern link starts at `0`, inside the parentheses.
In `grouped`, extending `p` past the test gets E0503 on `1` inside
`((1))`. Check the complete inner literal before attributing that
diagnostic to `n`. Compiler edits can agree on both sides of a
wrong release date.

## What is in the parameter?

In [ink](119/changed_pen.rs), the field still belongs to the place
spelled `pen.ink`. Reading `pen` there gets the value assigned
from `other`. [Replay](../src/steps/replay/loans.rs) follows the
definitions of the parameter local up to that instruction. Require
the lifetime edge at each transfer, the two edges through the address
at the projection, and the exact read of that installation on that
local. The parameter must be shared and its carrier must have no
local loan to pass on.

The [witness reader](../src/steps/audit/witnesses/holders.rs)
reconstructs each pointer definition and checks the receipt on its
use. It follows the field operand to the return place through private
adjustments. The origin must agree with that receipt, including a
call result in `Pen::label`. In `back` the first and last values have
the same origin. [Substituting](../src/steps/audit/tests/fields.rs)
the first receipt in both histories still fails.

At [the call](fields.rs), both inputs share the result lifetime.
Rustc rejects either exclusive borrow before the print and accepts
both afterward. This still follows from [the signature](57-getters.md).
The rule for a field remains a direct final address through a
shared parameter. [Choices involving that projection](../src/steps/written/branches.rs)
remain outside the drawing.

## Which neighbours must still be adjacent?

For a call whose result fills the place of an arm or an argument,
see [where the intervals touch](119-result-places.md). The receiving
place can require a loan at the very instruction returning the value.

The line numbers below identify the questions at `098ad4b2e`.
The first four demands were removed in [step 116](116-waiting.md).
The rest concern public events. Private compiler instructions can
lie between those events.

| Place | Why |
| --- | --- |
| [holders.rs](../src/steps/audit/witnesses/holders.rs) 1058 | For a mutable return, `names` checks the operand when the unique return pointer is defined. Its use at the return terminator allows intervening drops. |
| holders.rs 1092 | The shared view follows that same rule. The additional check identifies the call and the one receiver loan carried out. |
| [coverage.rs](../src/steps/audit/contract/basis/coverage.rs) 382 | The consumer identified for this call must be its return. The last local demand of the receiver is at this call’s completion. |
| [replay/loans.rs](../src/steps/replay/loans.rs) 1468 | `returned_loan` requires the return operation at the instruction defining `_0` and demand through its final use. No position at the end of the public list is required. |
| holders.rs 154 | When present, `Complete` and `Call` are the two halves of one call. [Replay](../src/steps/replay/loans/calls.rs) dates both at that call and [chains](../src/steps/audit/contract/basis/chains.rs) checks adjacency. Without a completion the operand itself gives the start. |
| replay/loans.rs 817 | The [temporary](../src/steps/written/borrowing.rs) is the borrowed String clone in the only explicit argument to a statement `push_str`. Its hidden slice conversion leaves no public event. |
| [witnesses.rs](../src/steps/audit/witnesses.rs) 556 | The receiver is already reserved. After borrowing the clone there is no later argument, only completion and delivery of unit. |
| witnesses.rs 584 | The statement ends at the semicolon. Unit needs no destructor and the one temporary owner must be dropped there. [Branches with this temporary](../src/steps/written/branches.rs) are excluded. |
| [contract.rs](../src/steps/audit/contract.rs) 1360 | In a [built-in update](80-updates.md) all right-side work, including a save, retirements and the join, precedes the implicit left read. This check relates that read to the calculation. |
| contract.rs 1411 | [Replay](../src/steps/replay/mod.rs) matches the old operand to the direct destination. Reading it, computing and writing the scalar are one built-in update. |
| contract.rs 1427 | With a dereference, the same operation uses the current pointer after the right side. The implicit load and store must select the same place, even if [the pointer changed](80/change_pencil.rs). |
| [references.rs](../src/steps/audit/contract/references.rs) 83 | [Only an initializer](../src/steps/roles/rules.rs) gets the private indexed element copy. Its one scalar load writes the new binding immediately. The [pointer witness](../src/steps/audit/witnesses/holders.rs) checks the temporary’s use at this write. |

## Where does the tag belong?

A [variant test](117/which_variant.rs) reads a whole place.
[Replay](../src/steps/replay/control.rs) follows the private tag to
the switch. The [contract](../src/steps/audit/contract.rs) requires
the turn to consume that read once. It can be a [conflict](117-tests.md).
It supplies neither an address nor a copy or move of the enum.

| Place at `098ad4b2e` | What this list accepts |
| --- | --- |
| [replay/loans/calls.rs](../src/steps/replay/loans/calls.rs) 580 | Suppliers of a reference actual with a carrier at the call. A discriminant temporary holds an integer. |
| [references.rs](../src/steps/audit/contract/references.rs) 132 | Origins at positions whose lifetimes the signature ties to the result. A test has no such reference operand. |
| references.rs 484 | An argument that carried this particular loan to the call. A tag read carries none. |
| [loans.rs](../src/steps/audit/contract/loans.rs) 410 | Earlier writes supplying the same pointer to a name. Inspecting a tag installs no pointer. |
| [claims/basic.rs](../src/steps/audit/contract/references/claims/basic.rs) 115 | Evidence for copy and move words. A direct variant read has the distinct test claim. |
| [basis/coverage.rs](../src/steps/audit/contract/basis/coverage.rs) 206 | Demands from the loans of a saved argument. When a choice supplies that argument, follow the chosen value, independently of what selected the arm. |
