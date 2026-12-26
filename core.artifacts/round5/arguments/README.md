# Underline the input while it is being evaluated

`ledger::decorate_call` used the expression of the consumer even when a transfer took place in an earlier input. `source::piece` also always expanded an argument out to the macro call. The old check that the underlined bytes agreed with the recorded bytes cannot tell if those bytes identify the right operation. A trial that examined just branch membership missed both the repeated argument and a same-line formatting expression.

The checker now retains a single direct input from the written expression when there is one. A call on a variable also supplies the callable. For a separate operand inside the invocation it can return the original span, even when the outer invocation is a macro. A token from an expansion outside that invocation cannot supply the piece. A simple `drop(t)` or `s.len()` can still carry the whole expression. For an explicit borrow known to outlast the call the loan still begins at the argument.

## Which decisions changed

[call_selection.py](../../tools/call_selection.py) takes the call's list of arguments from the raw compiler terminator. It checks a separate written input inside an argument, one of several arguments or a written macro argument. It requires an actual sentence index as well as the range. A first trial missed the dot and arrow of the [callable variable](operands.rs) by counting only the visible arguments.

| Set | Dot inputs | Arrow inputs | Require separate pieces | Wrong before | Wrong after |
|---|---:|---:|---:|---:|---:|
| [Main before](before/main/call-selection.json) and [after](after/main/call-selection.json) | 26,190 | 4,578 | 13,978 + 1,129 | 13,258 + 1,101 | 0 |
| [Extra before](before/extra/call-selection.json) and [after](after/extra/call-selection.json) | 345 | 128 | 66 + 14 | 63 + 14 | 0 |
| [Controls before](before/examples/call-selection.json) and [after](after/examples/call-selection.json) | 83 | 46 | 33 + 22 | 31 + 20 | 0 |

Replacing the piece with the surrounding call was rejected for every required input. The other screen looks for one input underlining another on the same dot, even when the other call has a different name. That affected [107 dots before](before/main/dot-operands.json) and [none after](after/main/dot-operands.json). It counts the broader spans separately from the narrower property above.

[Main](after/main/mark-pairs.json) retained all 582,264 marks. On 3,778 pages there were 14,655 dots and 1,915 arrows with changed details. Of 42 changed captions in the data, 35 were for signs whose printed names stayed the same. On [seven dots](after/main/changes.json) the words changed too. Four place the reborrow at the `break` operand before a possible release on the other way. Three exposed repeated sentences on distinct indexed operands. The count increased from 148,612 to 148,615 sentences on dots. [Extra](after/extra/changes.json) changed 86 dot and 27 arrow underlines and kept all the words.

[370 active library tests passed](test.log), three ignored. The [80 compiler trials](compiler.json) had 24 intended refusals. [232 raw pairs](after/main/dot-steps.json) still need the earlier order analysis and [two reports](after/main/delivery.json) still require distinguishing producer and receipt. The original end checker continues to return a failing status. The [item checks](after/main/hover-links.json) found no errors.

## Reading the marks

The [first and second moves](call-0.png) have different underlines, with the refill between. The [formatting call](call-1.png) borrows the first `s` before calling `len` on the second. The test for [the Book-style example](macro-0.png) used to require bytes 890..937. The first t is borrowed at 920..921. A new use that clears t in the following argument is refused with E0502. The assertions about both function names and tokens still stand. The [vector arrow](macro-1.png) now points to only the input a.
