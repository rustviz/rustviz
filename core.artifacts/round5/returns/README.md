# Does the borrowing path have a return?

[These two functions](../../../rustviz-plugin/tests/rare/terminal_calls.rs)
have identical bodies. A caller of [the first](checked-0.png) sees
`-> !` and no normal successor. A caller of [the second](checked-1.png)
sees a return target. RustViz now says “stop borrows s immutably.”
Only the second gets “until it returns.” The same rule applies
[through a function pointer](checked-2.png).

An [assertion](checked-3.png) can return on the path that doesn't borrow
`s`. The path that formats `s` ends at `panic_fmt`. Compare a [test and
message on the same row](checked-4.png), [ordinary formatting](checked-5.png)
and [an earlier borrow ending on the same dot](seen-0.png). The other
two images show a [reborrow](seen-1.png) and a [field](seen-2.png).

## Why this got through

The checker had established that every end of the loan was in the
invocation. It used that result to promise a return. It now also asks
whether the receiving call and every last call in that invocation have
a normal target. The drawing distinguishes a loan confined to a
nonreturning invocation from one that outlives a call. Both can use
the existing short sentence. The distinction keeps the operation in
its original position with the same underline.

Checking for a certain end, a matching point, or a common macro let
the error through. [The additional check](../../tools/call_returns.py)
looks at the compiler's terminator targets and excludes cleanup blocks.
It follows both the receiving instruction and the actual releases. For
addresses that have no BorrowIndex, the witness table now exposes the
internal issue number and any reborrow. Adding that information alone
left [all 582,340 marks unchanged](main/evidence-only.json).

## Results

Of 21,307 call-borrow claims on main dots and 21,273 on call signs,
17,439 and 17,431 respectively promised a return before the change.
The witnesses covered 21,367 distinct loans at calls. Forty promises
on 26 pages failed, both on the dot and in the data on the sign. In
34 cases the receiving call itself had no continuation. The other
six went through a formatter. The 17,399 remaining promises on dots
and 17,391 on signs all have supporting edges. Removing the ordinary
target at either end was detected in 34,862 witness checks per end.
The checks also rejected adding the promise back to the 80 changed
claims. There are still 222 shorter claims on each kind of mark
without a matching last use in this comparison. They make no promise
of a return. This check gives no verdict on the length of those
borrows.

Of 76 extra drawings, two changed, five dots and their call signs.
The two controls [calls](stops.rs) and [macros](report.rs) had 15
affected pairs. The only text change in all three sets was the
omission of “until it returns” where unsupported. No source pieces
changed. The links from claims to hovers still check out. All 402
active tests passed, three ignored, counting the subprocess once.

[196 compiler checks](return-probes.json) gave 104 acceptances and
92 rejections. [The generator](../../tools/return_probes.py) compares
signatures, ordinary calls and function pointers, and moves, writes
and reads at five positions in and around an assertion. Eight moves
also led to a second error at the format placeholder. Both exact
diagnostics are required in those trials.
