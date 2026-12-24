# One value returned by an expression

[The short circuit](example.png) used to show two possible results on separate rows. [On one row](wide.png) it showed the same result twice. Rustc stores a value in the return place in each arm. Each evaluation supplies **one** result. The new page has one arrow on the last row of the expression. Its evidence names both stores. The same rule works for [several arms](nested.png).

## How to tell

An expression can make its own result or pass on a named operand or the result of a call. Only stores of the same freshly computed result are candidates. The table tracks a bit on every way from the source entrance, including paths going around a loop. It looks for a second store, an exit with no store, a candidate the entrance never reaches and an expression with no exit. Any one of these rules out a combined return. A distinct source, a transfer to a different place and different conditions on the return also stay separate.

The tests in [evaluated_returns.rs](../../../rustviz-plugin/tests/rare/evaluated_returns.rs) exercise the [two spellings and a three-way choice](short.png). A call on one of the exits and an early return in a different statement are negative controls.

Across [4,706 written examples](operation-groups.json) there are 83 groups of repeated stores in 81 programs. For 62 groups in 61 programs every path to an exit includes exactly one store. 11 groups occupy one row, 51 occupy more than one. The other 21 have paths with no such store. Seven of the 21 have a separate introduction for the caller's path. [The independent check](../../tools/return_evaluation.py) starts at every exit and looks back through the compiler graph. It verifies the stores, their relation to the statement, and the destination, row and individual causes of the displayed arrow. Removing or doubling each of the 153 stores fails the check. The previous rule by row would mark 34 of them possible in 23 programs.

## Checking the result

[Event coverage](event-coverage.json) also checks that the combined verdict reaches both the claims and the caption of the SVG. The [comparison of drawings](../../tools/receipt_pages.py) compares all other marks with their claims and checks the `data-rv-site` attribute on the arrow itself. The former certainty is recorded by store even when several arrows became one.

To repeat, run inside the same Steve allocation as the other checks on a page archive written with `pages.py --checks`. `OUT` is a results directory.

```sh
python3 -IB core.artifacts/tools/event_coverage.py "$AFTER"
python3 -IB core.artifacts/tools/operation_groups.py "$AFTER" "$OUT"
python3 -IB core.artifacts/tools/receipt_pages.py "$BEFORE" "$AFTER" "$OUT"
```

## Results for 59a

[Both builds](receipt-changes.json) reproduced all 61 changes among the 4,765 shared inputs. Of the [188 return arrows on the affected pages](receipts.json), 97 remain. The 153 stores in the 62 combined results account for the entire difference. Two surviving closure returns have new IDs. The outer match used to take the first ID on those rows. The check requires that it has moved, that all the closure's SVG data except that ordinal remains identical, and that the body and instruction are unchanged. All [59 previous controls](rare/receipts.json) stayed the same. The only changes among the [24 layout examples](pairs/receipts.json) were the two spellings of the short circuit. Six of the eight narrow and wide pairs agree directly. The guard with `continue` and the drops at different braces remain different.

[All changes in the supplied judge](return-verdicts.json) concern caller receipts. It lost 144 confirmations and gained two. It reported **51 more undecided** because it found no result store on the row of the common exit. Each instruction is located on one of the ways to that exit. The reverse path check and the SVG check both cover those cases. The raw results stand. [Rule set 37](reader-delta.md) remains at 364 findings on 195 programs, [rule set 49](reader2-delta.md) at 551 on 291. The sixth and ninth reviews still flag 5,787 on 1,541 and 2,986 on 1,172. [The probe comparison](probe-counts.json) pairs every objection, 853 about states and 31 about words. All 197 active plugin tests passed, with three ignored. The wording check found 73 of 77 forms. Forms 7.5, 16.2, 20.1 and 22.1 remain unused.

For the extra comparison of verdicts, run `python3 -IB core.artifacts/tools/receipt_questions.py "$BEFORE" "$AFTER" "$OUT"` after running the judge on both archives.
