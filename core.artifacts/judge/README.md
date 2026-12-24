# Fixing the judge with the page held still

All changes here start from the 4,706 pages drawn by `fddae3f7`. I kept the raw grades, translation and the [first ten proofs](../tools/account_strict.py) unchanged. The three counts in disputes / programs are 6,720 / 2,203 raw, 4,676 / 1,589 matched and 3,855 / 1,252 on the frozen proofs. The changes below are additional tests of those last 3,855 claims. Each needs a witness for the particular disagreement. A successful match is evidence for that part of the claim only. A different objection, even to the same sentence, needs its own proof.

`python3 -IB core.artifacts/judge/rejudge.py DIRECTORY N` applies the first N changes, reruns all their negative controls against the whole set and writes the per-question decisions (same order and length as `instruction-proof.jsonl`). DIRECTORY holds the raw inspection pages, source map, original verdicts and trace. [Inputs](evidence.py) are the challenged assertion, drawn location and endpoints, the actual source and the separate compiler event dump made before the page. None of the rules can read the core's account of where a value went, its loan analysis or the mark's explanation. Controls change the question or take away a necessary piece of evidence. Every one has to stay in review. Summary files include examples and the separate number of programs affected.

## A temporary that is actually dropped

[3,855 / 1,252 → 2,892 / 1,062](review1.json). The disputed fact was either the destination of the operand (506) or an endpoint in the picture (457). An outer call or expression need not be the first owner. An argument can itself need destruction on a normal early return before the call.

[The check](temporary.py) needs a named type, a real unnamed place and a non-cleanup drop of that storage or of an owned part in elaborated MIR. An argument transfer needs the actual move or copy, followed through single-successor direct assignments. A call result needs a returning call to the named function. A borrow going back needs the exact loan, mode, borrower and end edge. The drawn columns and the two ends encoded in arrow IDs must agree. Claims about conditions or about how long a loan lasts stay separate.

All 6,519 controls stayed in review, including substituting another temporary of the same type 290 times, and removing the runtime evidence 963 times. The check finds 17 of the original hundred, all independently graded as judge errors alone.

## A call across lines or a closure across bodies

[2,892 / 1,062 → 2,550 / 937](review2.json). A probe below a call's opening line can be inside another argument. A probe outside a closure can find the old outer variable. Neither answers the question on the page.

[The check](calls.py) proves 126 short loans by following the borrow to an argument and requiring its exact end on the normal return edge of the named multi-line call. A shared reborrow with no index needs a unique initializing loan that ends there. There are 147 closure parameters with the actual field number and name, type and drop requirement of the operand used to construct the matching closure. There are 29 reads of closure fields inside the body, 18 moves or copies into a closure constructed directly in the return place and 22 call results that reach the recipient through a temporary on another line. A captured reference cannot prove that the closure owns its pointee.

The 2,102 new controls include taking away the closure constructor, changing the call, parameter, transfer endpoint or type, and leaving only cleanup ends. All 8,621 controls stayed in review. The additional 12 finds among the hundred are all judge errors alone.

## A Box with a moved part

[2,550 / 937 → 2,409 / 862](review3.json). The [drop test](boxes.py) checks the exact owner and projection, its initialized state and the absent part behind the dereference. A drop expansion must have either an explicit destructor on this receiver (154 sites) or a retained drop of this Box (three sites). Starting at these blocks and working backwards, every normal path from every entry to the expansion has to reach one. A single judgment can cover several sites on the same row. Cleanup calls do not suffice.

All 705 additional controls stayed in review, including adding a real path around each drop. Cumulative controls 9,326. Six of the eight Box cases in the hundred are proved, all judge errors. No. 83 has a second, conditional site at that row and no. 87 has the dot on a jump before the destructor's source line. They stay in review.

## A function pointer

[2,409 / 862 → 2,270 / 842](review4.json). [The comparison](function_pointer.py) tests the outer constructor of the unshortened type rustc gives the exact local. The binding must be Copy, require no drop, be in the drawn column, and have the corresponding parameter or assignment for an arrival. Of these 139 type claims, 34 have a higher-ranked binder and eight return `!`. These counts can overlap. This proves the noun only.

All 1,249 further alterations stayed in review, including a function item with the same signature, a reference to a function pointer, a closure and an Option containing the same type. Total 10,575. Three more of the hundred are accounted for, all judge errors.

## A loan that ends on one arm

[2,270 / 842 → 2,098 / 812](review5.json). [The check](arm.py) finds a unique normal end from the lender, mode, body, written row and any holder. It computes live transitions from the borrow up to compiler end edges, excluding imaginary edges and invalid switch targets. An overlapping loan that survives the edge blocks the proof. A named or drawn holder needs an actual chain of transfers without a move or replacement on the way to the end.

There were 95 entries on a separate row, 33 conditions matched to a boolean switch and its actual polarity, 32 entries into an empty match arm and 12 loop exits with a returning alternative. An unqualified end on the test row does not pass. All 11 judge errors about releases in the hundred have independent proofs. All seven page errors stay in review.

All 1,557 additional controls stayed in review, including a surviving loan, an imaginary end, moving the end to a sibling, reversing a condition and changing the lender or holder. Total 12,132.

## Possible moves through alternatives

[2,098 / 812 → 2,098 / 812](review6.json). The reason changes for 74 disagreements in 23 programs. None of those 74 can leave review. The page says the value may be missing because it has yet to be initialized. The original judge says the value is available. Rustc gives E0382, a move, in every one.

[The test](patterns.py) identifies two incoming assignments to the same binding, moving from different places and sharing a successor, on the edges rustc checks. The disputed field is moved on one of them. The other leaves it in place. In all 74 the move in question is on an alternative that cannot run. A use of the exact field on a separate copy must get E0382 with a secondary span at the very binding in the alternative. In 72 cases the name is already present. For two anonymous tuples the edit names a tuple of plain names first and checks that control separately. One edit serves two marks, for 73 distinct edits.

All 74 proposed corrections are accepted as controls. All 444 further false changes stayed in review, including definite moves, wrong projections, wrong lines and the original uninitialized explanation. Total 12,576. The original [trace](trace.jsonl.gz), [frozen proofs](instruction-proof.jsonl.gz) and [repaired judgments](review6.jsonl.gz) align one for one, 6,720 each. In the original hundred, exactly 49 leave review. All 49 had been graded as judge faults alone. Four more now have E0382 evidence explicitly recorded and are still in review. All four had been graded as faults on both sides.

## Written names of operations

[Rule 7 on 55a](../round4/arm-ends/55a/review7.json) takes 5,625 questions in 1,500 programs to 2,897 in 1,151. [The same rule on 56o](../round4/arm-ends/review7.json) takes 5,779 in 1,508 to 3,051 in 1,160. The difference of 154 stays visible. On each version the [new test](operations.py) matched 2,728 reports in 491 programs. The written destinations were `?` (907), “the call” (816), `[]` (584), `+` (258), `*` (70), `+=` (45), `-` (27), `..=` (9), `%` (9) and `-=` (3).

The questioned operand must be a move or copy of that exact place in the compiler dump, in the span of the mark. A temporary can intervene. Each link must assign to an unnamed temporary and have just one consuming operation on a straight path. [Reading the source](operation_token.py) requires agreement with the compiler's lowering and actual call site. For instance, seeing a plus sign somewhere on the line cannot prove `+`. The proof for a function endpoint also checks which side of the drawn arrow leads to that function. Certainty of a possible transfer is outside this test. All 15,539 additional negative controls on each version stayed in review. The [diagnostic](../tools/operation_evidence.py) can consult the drawing to investigate a path. Rule 7 uses no path from it.

## Automatic dereference, both ends of an arrow

I [followed raw stores](receivers.py) through `Deref` and `DerefMut` for all pages. A receiver is the first written operation that consumes the adjusted reference. A variable that already received the loan is still that first holder even if a later use calls a method. In `s.trim().len()` the first method is `trim`. A coercion into a named binding stops at that binding. On [55a](../round4/arm-ends/55a/receivers.json), [56o](../round4/arm-ends/receivers.json) and [56p](../round4/arm-forks/receivers.json), 2,596 names of operations, 44 receiving bindings and 56 bindings before a later adjustment matched in 786 programs. All 8,088 replacements by `deref`, `deref_mut` or a nonexistent method failed. Two marks still need work in `no_crash/arrows_many_on_a_line`. The input is `&(*temp().0)[..]`. Its written dereference is parenthesized. The picture reads “the call”. The separate test finds `[]` after following the compiler's dereference. This is a reason to check the distinction between an explicit and an implicit dereference. None of these name checks disposes of a separate question about a loan's duration.

[Rule 8](choice.py) needs a raw switch, a real end on one successor, the loan reaching another successor, a path from the loan's issue to the written holder and no overlapping surviving loan. It checks the possible end on the holder's dot. [Rule 9](landing.py) gets the two positions of an arrow from its drawn shaft, head and the circles to which they are attached. The identifier gives only the starting row. It requires the origin at the switch and independently checks the lender at the arm's entrance. A missing head, a displaced end or the opposite branch are among the rejected alterations.

| Pages | Through 6 | Written names | Holder at choice | Two positions |
|---|---:|---:|---:|---:|
| 55a | 5,625 | 2,897 | 2,896 | [2,896 in 1,151](../round4/arm-ends/55a/review9.json) |
| 56o | 5,779 | 3,051 | 3,050 | [3,014 in 1,160](../round4/arm-ends/review9.json) |
| 56p | 5,771 | 3,043 | 3,042 | [2,973 in 1,169](../round4/arm-forks/review9.json) |

Only one question on each version met every condition of rule 8. Rule 9 proved 0, 36 and 69 more. Their negative controls caught 8, 512 and 974 alterations in all. A new rule is tested against the earlier rules' bad answers too.
