# One borrow can supply several bindings

Integrated the work on arrays, projected stores through unnamed temporaries and borrows into patterns from `0d2b2de08` with the ordering and link changes through `97f1883af`. The [original investigation](../../silent/fixes.md) records the missing cases before each repair and the attempts that lost evidence.

Routes through a temporary used to demand a single consumer. Several destinations could give a borrow no destination at all. rustc supplies one loan and can supply multiple uses of its reference on the same path. A single loan can now keep those holders together, with an arrow for each destination. The drawing previously took its completeness check from that same shortened list of destinations. The additional checks start with raw compiler operands, missing explanations on the page and duplicate sentences per loan. The test of repeated pattern moves still requires **exactly one** route per move with the expected sequence of operands.

| Compared with 97f1883af | Programs | Before | After | Identical | Changed dot records | Changed dot hovers | Added arrows | Added signs | Removed |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| [Main](main/mark-pairs.json) | 4,706 | 581,927 | 582,264 | 578,272 | 3,655 | 264 | 120 | 217 | 0 |
| [Extra](extra/mark-pairs.json) | 73 | 9,055 | 9,061 | 9,001 | 54 | 3 | 3 | 3 | 0 |

A borrow receipt has an optional record of its holders. This accounts for changes to the data on many more dots than changed their hovers. Both the [main](main/hover-links.json) and [extra](extra/hover-links.json) item checks passed. [369 active tests passed](test.log), three remain ignored. The order check still lists [232 pairs](main/dot-steps.json) and [nine in extra](extra/dot-steps.json). The [two end warnings](main/events.json) still have the earlier [call, loan end, delivery evidence](main/delivery.json). The joint command returned a failure because that original check still refuses them.

* [Silent marks](a.log). 7,291 + 247 compiler checks before the planted cases. The single report on main is still the unreachable line between two returns in `both_exit`. The header count includes 59 statics on 25 pages. 250 of 250 planted changes were detected.
* [Missing arrows](b.log). 660 candidates on 358 main programs and 13 on nine in extra, the same totals as the incoming version. The list includes intended omissions, including intermediates before `?`. Every candidate remains in the counts. All 147 planted omissions were detected.
* [Duplicate sentences per loan](c.log). No duplicates, including the 74 marks with several holders. All 124 splits were detected. None of the 74 used the two passive reborrow forms in the incoming catalog. Those forms still await the decision recorded as open in note 162. The catalog has 24 kinds and 97 forms at this point.

I looked at the browser pictures of the [two holders](after-0.png), [move into a vector](after-1.png), [repeated reference](after-2.png) and [copy into a nested array](after-3.png). The vector picture still underlines the entire call instead of just its argument. That is also visible with several contributions to a single dot.
