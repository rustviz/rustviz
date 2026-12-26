# Which happened first on a dot?

At 47af122f0 a dot sorted by written end, role and starting column. It delayed a release behind the steps using the loan. The rest of the facts had no order constraint. An assignment can evaluate the right operand before anything on its left. A guard uses its prospective binding before taking the value. An equal claim can even stand for two successive actions with a change between them. The drawing needs to ask which steps can follow which others on a single visit and which of those steps the particular mark represents.

`event_coverage.early` asks about ends. Other checks for missing actions still pass with every pair reversed and with successive identical actions sharing one sentence. The M2 checker plants reversed pairs, including moves and reads (25/25 found on main). It works from claim subjects and rustc, so does not always know whether a move represents the input or the later receipt. It does not see coalesced actions. The second screen here uses the exact input of each sentence and independently recovers graph order. It cannot catch a wrong input chosen by the product. Keep both.

## First measurements

Draw with RV3_CHECKS, which now records `steps[mark index][sentence index]` as pairs of part and reason indices for dots. Run `tools/dot_steps.py DIR` on each archive, then the table session's `prop_m2_order.py DIR --jobs N --out DIR/m2.jsonl` (snapshot 3290a7523ad140a92b80ab289986a221905daf83f2b3d88cbe2dd919403afe70) and `tools/dot_compare.py DIR`. Each dot contributes one pair per two represented causes from the same body part. Compare their first appearances. A call supplying a replacement can have separate production and delivery steps. For the receipt take the column's store. Exclude natural loop back edges by dominance, distinguish jump entrances and retain disagreements between rustc's ordinary and checked graphs.

| Before | Pages | Reversed step pairs | Marks | M2 pairs | M2 marks | Marks in both | M2 pairs also reversed by steps |
|---|---:|---:|---:|---:|---:|---:|---:|
| main | 4706 | 1869 | 1509 | 1315 | 1231 | 1062 | 1122 |
| extra | 73 | 132 | 69 | 54 | 53 | 47 | 48 |
| controls | 2 | 21 | 14 | 14 | 12 | 11 | 12 |

These are candidates. On main the check covered 154,447 reasons on 111,655 dots. Of 61,320 pairs, 26,425 ran forward, 6,233 were separate, 7,375 shared a point and 19,418 shared a sentence despite different steps. Of the last group 18,903 were pairs of exit reasons. A drop and the end of storage often explain one exit. Eight pairs of part drops shared both a point and a sentence. The graphs disagreed for 109 pairs. M2 alone flagged 169 marks, the steps alone 447. On 185 of M2's pairs the input locations differed, and eight were separate by the step graph. The compressed records include the mark, actions, locations, sentence positions and program. The two suites and controls are kept separate throughout.

## Follow a visit

The drawing keeps predecessors in its existing acyclic graph of visits. This graph already separates entrances to shared cleanup, edges with a release, and loop iterations. On the contributions to a dot it computes which can precede which. Use the written position among available actions. A receipt belongs at its store, and a loan that only describes the active call belongs at activation if rustc records a separate reservation. A reservation told as such belongs at the issue. The release waits for simultaneous uses. The drawing orders all contributions occupying one position before the page combines any of them. A per-action occurrence number keeps two successive effects separate while allowing alternative witnesses of the same action to share a bullet.

The first experiment imposed a total order. It reduced 132 to 17 in extra, but reversed some unrelated branches. A partial order per graph dot then lost an assignment at a painted dot shared by two graph points. The present comparison retains all 154,447 main reasons, 2,766 extra and 212 on the two initial controls.

| After | Pages | Reversed step pairs | Marks | M2 pairs | M2 marks | Marks in both | M2 pairs also reversed by steps |
|---|---:|---:|---:|---:|---:|---:|---:|
| main | 4706 | 236 | 200 | 358 | 318 | 7 | 6 |
| extra | 73 | 9 | 6 | 9 | 9 | 0 | 0 |
| controls | 2 | 0 | 0 | 3 | 2 | 0 | 0 |

The [main comparison](ordered/main/mark-pairs.json) paired all 581,927 marks. 1,867 dots on 1,057 pages changed, 1,477 in claims. Sentences on dots increased from 148,411 to 148,612. The number of ordinary ordered pairs sharing a sentence fell from 19,418 to 19,134. In extra 71 of 9,055 marks changed on 21 pages, all dots. The [test log](tests.log) shows 55 page tests, 289 plugin tests and 20 words tests. Three are ignored as before. One child process also reports its result separately.

### Evidence for changing three expectations

* A guard can still read the whole Option. Moving its String binding then gives E0507. Once the guard succeeds rustc accepts mutating the binding and rejects using the whole Option with E0382. See the [guard hover](guard.png). The test keeps both the order assertions and the underlying source checks.
* In `assign_unmodelled_place`, rustc takes the mutable borrow at bb14[5], invokes IndexMut at bb14[6], drops the old element at bb15[1] and writes the replacement at bb16[0]. The test now checks the loan in force at the drop too. Trying to clear the vector in the index expression gives E0499.
* The formatting argument in `if_exit_borrow_end` has already borrowed t when the subsequent argument calls first_len. Moving an inserted clear from before the invocation into that argument gives E0502. The new control also swaps the operands and requires the opposite order. The assertions on the sign and tokens remain.

The [compiler controls](probes.json) ran 80 times, with 24 intended refusals and no other error. `tools/dot_probes.py` uses only rustc metadata. [Two moves](two-moves.png) now have three independent underlines, with the refill second. The pictures are from the trial before the last edge correction. A [call with repeated inputs](whole-call.png) shows the remaining span issue.

### Keep the disagreements

`tools/dot_review.py` accounts for all [236 raw pairs](ordered/main/dot-review.json). For 170 the cleanup itself supports the same exit as the later StorageDead. The field drop at the cleanup explains that exit. For 54 there is no path in either direction through the specified edges. The common instruction alone was too broad. Six compare a reservation with an explanation of activation. One assignment gives y its own value on one branch and replaces it on the other. Four involve a following restriction attached too early. One involves several guard restrictions on a slice at the same source position. In extra four involve scope and cleanup, four arise where alternatives switch the positions of x and y, one on a continue has two exit statements. The latter groups still warrant work. Eight pairs of unnamed members sharing one singular drop are unchanged.

Of 358 [M2 pairs](ordered/main/dot-compare.json), 344 used different locations from the linked inputs and eight were on separate ways. The six common reversals concern two-phase borrows. M2's old-drop-before-move group increased from 114 to 134. A single result can have both an input step and a delivery step. This matters for the [two new warnings](ordered/main/event-coverage.json) in the older end check as well. In `multiline_call` and `reassigned` the call runs while the old loan is live. The [rustc records](ordered/main/delivery.json) show the call's temporary, drop and LoanEnd, then the assignment from the temporary and the sentence's two inputs. `tools/receipt_steps.py` requires all of these and refuses any unproved case.

### What is still merged

* `Group::ordered` put a shared consequence behind the last contributing release within one piece. Across pieces the caption kept the first. The earlier check asked whether each use preceded a certain end. It had no planted case for a restriction preceding one of its prerequisites. `tools/dot_effects.py` found 423 restrictions linked to 459 releases in main, apart from 256 entry restrictions. Of the 34 with multiple causes, four have several distinct ends and all four appear too soon both [before](original/main/dot-effects.json) and [after](ordered/main/dot-effects.json). The new check rejects all 427 displaced prerequisites. It also records 46 cases of distinct scope claims on the same piece and place in main, 11 in extra.
* `drawing/ledger.rs::event` widened a move or a borrow to the call even when there were several inputs. The test for conditional arguments had only a branch within an argument. The [operand comparison](ordered/main/dot-operands.json) covers 25,970 call operands on dots. Of these 24,472 include a broader piece, often the intended whole call. Sixteen cover another operand of the same call on that dot and 102 cover another call's input. The two sets together cover 105 marks. `tools/dot_arguments.py` compares raw ranges, including spans in macro expansions.

## The final restriction belongs behind all its releases

A shared restriction is now one conclusion with the complete list of its inputs. The caption assigns each input its final position while collecting actions. The conclusion follows the last of them. Each release retains its own numbered piece in the [hover](following/proof-0.png). All inputs stay in the record. The [iterator](following/proof-1.png) makes a further borrow in between, and the [constructor](following/proof-2.png) has adjacent releases.

A scan for recorded `following` data in the complete archives selected 145 main programs and three in extra. I redrew these 148 programs. [Main](following/main/mark-pairs.json) changed four dots and one arrow on three pages out of 37,882 marks. [Extra](following/extra/mark-pairs.json) kept all 419 marks identical. All 423 restrictions with 459 supporting releases are still there. [Four early conclusions became zero](following/main/dot-effects.json) and displacing each prerequisite in turn still raises 427 of 427 faults. Extra kept six conclusions and rejected six displacements. [365 active library tests passed](following/test.log), three remain ignored.
