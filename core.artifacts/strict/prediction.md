# Before changing the source table

**I expect 2,927 questions to remain in review, 337 above the target.** This is a forecast, not a new goal. The stopping point agreed in note 39 stays at **2,590**. I will compare the actual result with every row below. New questions count, including those created by the switch.

I used the [frozen proof](round2/instruction-proof.json), the [breakdown by site](round2/review-sites.json) and [40 questions drawn at random](sample/README.md). In particular, 550 of the operand destination questions and 557 of the passage endpoint questions involve at least one temporary with an elaborated drop. Rustc requires these values. The judge often looks beyond them or fails to recognize their names. I expect those questions to persist even on a page that correctly distinguishes all written operations.

These are estimates of net decreases, in questions. An early return can affect several marks. I haven't added up the individual mistakes in the sample as though they were independent.

| Decision | Now | Fewer | Left | Basis |
|---|---:|---:|---:|---|
| Release of a loan | 1,178 | 720 | 458 | 183 new verdicts were previously undecided at the same mark. Many are invisible failure exits. A further large group has no apparent arm or a displaced end. Some genuine ends will still differ from the predecessor row used by the judge. |
| Destination of an operand | 1,001 | 250 | 751 | A whole operation should remove internal keepers, align receipts and identify the correct branch. A real temporary that drops before the next statement remains a destination. |
| Passage endpoints | 613 | 60 | 553 | About nine in ten involve a real dropping temporary. Expect improvements in direct transfers to a name and the caller. |
| State at geometric junction | 570 | 570 | 0 | The 176 forks, 244 ends, 118 joins, 23 changes and 9 starts have no independent right to state a value. Retain the geometry. Only a gap supplies a state. |
| State at insertion on line | 398 | 95 | 303 | The 107 type questions and many of the 164 path questions concern the vocabulary or the compiler's analysis-only edges. Some tests compare the wrong side of an operation. |
| Target and holders of a loan | 351 | 225 | 126 | 210 verdicts are on dots. Provenance through a particular operation should also separate the actual holder from an internal guard reference. |
| Destruction and remaining value | 285 | 83 | 202 | An exit before a join can settle drop certainty. Most of the 169 part complaints should survive, especially Box destructor calls. |
| Origin and destination of a borrow | 212 | 48 | 164 | 140 stretch questions include calls spanning several lines. The judge can stop at the first line inside the call. Some real borrowers will change. |
| State when a parameter arrives | 211 | 25 | 186 | The entry is a distinct site. Type and caller questions will persist, and the source position of many parameters is already right. |
| Operand classified as read | 128 | 44 | 84 | Some of these 125 disputed actions stand at the receiving row. Others are compiler operations with no separate name in the source. |
| Placement of scope exit | 103 | 75 | 28 | The correct exit can be separated from the cleanup and the enclosing block. Remaining cases include multiple exits on one row. |
| Duration of a loan | 43 | 14 | 29 | The end of a replacement can differ from its first line. The judge can still associate a drop with the start of the statement. |
| Move building | 40 | 20 | 20 | Following the operation ought to identify a recipient for some of the 20 disputed destinations. Operators can still look like constructions. |
| Branch condition | 34 | 19 | 15 | 26 concern whether a drop is conditional. Distinct entries can settle some, and distinct variant fields can still be conditional. |
| Holder going | 8 | 3 | 5 | A few direct handoffs should become visible. An out-of-scope name in a relation needs its own proof. |
| Reason changes | 5 | 2 | 3 | Placement may account for a few, with reads and writes on one mark remaining ambiguous. |
| **Total** | **5,180** | **2,253** | **2,927** | |

The original baseline remains 9,157 raw, 6,993 on the first match and 5,180 on the ten instruction proofs. The judge, translation and proofs stay fixed. Wrong judgments in the sample are still in the denominator. The seven structural checks, SVG and marker checks remain independent requirements.

## Change to the stopping rule before the switch

Note 40 arrived after I committed these estimates and before I started the new table. The previous mark of 2,590 remains in the comparison. The deciding test now estimates misleading **claims on the page** from [100 fresh questions](../tools/sample_hundred.py), seed 20261225, sampled without replacement from the full post-switch review population. I will count both Page and Both and multiply their fraction of the sample by the review count. The limit is **1,350**, without rounding for the comparison. The question file goes to the coordinator separately from my judgments.
