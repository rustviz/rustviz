# When a reference goes unused

**An unused reference has one result sentence on a function sign.**
In [copies](37/unused_copies.rs), compare lines 6, 8 and 9. On the
first two, the ƒ at the end of the argument arrow also explains
what happens to the result. On line 9 another arrow takes the
result into q. On line 10 a separate arrow back to x ends the
borrow. Its own ƒ belongs to that end. Only the input sign gives
the result sentence and links all required positions.

## Find a sign of this call

**A sign can explain a discarded result exactly when it belongs to
the same call.** Use the call event, even when two calls of id
occupy one line. The [writer](../src/steps/page/describe/results.rs)
gives each producer its destination before drawing the first
arrow. Select a consuming call with a shared result and no
destination. Inspect the immediate inputs in event order.

* A read, a borrow or a finished construction delivered to this
  call has its own arrow and ƒ. Reserve the last such ƒ. Folding a
  direct end into the borrow keeps this sign. A by-value read can
  also explain the unused result on its dot and arrow. The verb
  still distinguishes a copy, a move and a slice.
* A constant or a calculation has no arrow into the call. A
  forwarded result has the inner function's sign. If there was no
  input arrow, use the first arrow back to an owner. In
  [ends](37/unused_ends.rs), line 12, the outer id has just this
  arrow. An argument end whose operand differs from the original
  issue always has a separate arrow. The only other argument end
  is a direct borrow, which already has an input arrow.
* Otherwise keep a sign for the result itself. Compare the literal,
  empty call and forwarded constant in [signs](37/unused_signs.rs).
  No operation on a place supplies a sign to the receiving call.

These cases exhaust the input forms. In [inputs](37/unused_inputs.rs),
the last arrow on line 13 carries i, but choose requires the first
operand. The links on ƒ still name choose and p. An argument with
no lifetime can change where a sign goes without changing what
the result requires.

## Check the dates and the links

**The disposition of a result does not date its return.** The use
of the expression is fixed in the source before the arguments run.
An attached sign has a Function fact. Its height still dates its
arrow, even if another argument runs later or a closing brace
intervenes. The statement on ƒ holds on normal return. It imposes
no claim that the return has happened at this height. The result
has no outgoing value transfer, new holder or drop. Borrow ends
retain their own checked dates. A separate sign has an Event fact
and still dates the result itself.

The [independent reader](../src/steps/audit/contract/results.rs)
reconstructs the consumers and the [transfers](../src/steps/audit/contract.rs)
from replay. Input transfers are keyed by their producer events.
The remaining release transfers follow in loan-end order. The
last incoming transfer therefore selects the same sign as the
writer. In its absence the first release from this call selects
the first separate end. If neither exists, require a free sign.
[Read the actual signs](../src/steps/audit/marks.rs) at the ends of
the arrows and check the unpaired signs separately. Check the
callee and every selected operand from the result record, including
repeated arguments. This preserves the [placement bound](delivery-proof.md).
An attached sign needs no new track. A free sign uses the existing
forwarding rule.

[Page tests](page.rs) check both copies on line 15, the end on line
10 and all three positions of the multiline call. [Altered pages](../src/steps/audit/tests.rs)
exchange the links of the two copies, change both projections of a
sentence or swap two hovers on the same row of the same call. Each
must fail publication. The [library reader](../../rustviz-lib/tests/common/page.rs)
independently matches the sign to its arrow on both axes. On line 7
of ends the two arrows share a height.
