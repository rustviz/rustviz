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
