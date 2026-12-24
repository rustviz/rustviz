# Where arms meet

A gap is the position a new statement would have in the source. In [the labelled block](../../../rustviz-plugin/tests/inline/label_breaks_labelled_block_left_from_a_loop_inside_it.rs), one path passes through `drop(name)` on L8 and another breaks out early. On the way through the drop, a read between L8 and the brace on L9 is rejected. A read just after that brace is also rejected. The first point sees a move. The second has two incoming paths, one with a move and one without it. The two strokes now meet at L9. The single stroke to L10 says the value may have moved. The dot of the next statement stays on its own instruction.

## How the drawing gets there

An entry into a written arm belongs to the arm's span. A silent compiler check with an end of a loan supplies a position for a mark, even if there is another instruction after it. At a loop exit the returning path carries the position of the test it repeats. A scope that ends on a way out cannot be painted earlier than the last code on that way.

A moved or unusable value can still have a binding. To check whether a binding always goes out of scope, count visits that still have the binding. In [the two exits](../../../rustviz-plugin/tests/rare/ways_into_an_exit.rs), `value` may go out of scope at the inner return and goes out of scope on the remaining path at the end of the function. A destructor releasing the loan is placed once for the holder, lender and transfer, including its certainty.

A piece carries the compiler edges that it represents. Where a shared cleanup is drawn separately for each exit it also carries the separate inputs until an instruction changes the state. The drawing closes the incoming lanes at the first shared gap. If the last pin of an arm is there, a short slant joins the paths below the pin. The [input check](../../tools/stroke_inputs.py) compares the sets of initialized, uninitialized, stored and ever initialized values, loans and missing parts at the meeting. Being partially moved requires a value on some way and a missing part on some way. Taking the union of the individual answers to “partially moved” loses that case.

## Rejected versions

The first trial, 56i, left the strokes separate and gave each its own state until the later row. That made a branch that kept its value appear to allow a read after the join. The written position check found 423 wrong sides and 76 wrong gaps. State disagreements went from 850 to 1,032 and 77 refused reads lacked an explanation. Extending the reference to support a return pin also put 127 pieces after its last use.

Moving the actual join in 56l brought the state count back to 850, the unexplained count back to zero, and the written position and after-use errors to zero. Omitting the arrow on an idle branch then lost 471 expected visits. The lender still had its explanation. The older reader went from 412 findings in 230 programs to 366 in 197. Those gains include the omitted arrows. The structural check still counts every missing visit.

## Holding the arrow, 56m

On one exit a holder may have no further use. Its last stroke still reaches the decision. Attach that dot to the actual stroke there. Retain the event at the original compiler edge and the lender's pin in the arm. A shared destructor uses the same position for both.

In [`else_if_condition_row_1380`](../../../rustviz-plugin/tests/else_if_condition_row_1380.rs), `r` has a dot on L10 where the first arm stops using it. On the other path `look(r)` is its last use on L11. The lender has two L11 dots at distinct positions with distinct explanations. The test checks the actual coordinates of the arriving and continuing strokes, the absence of any reference stroke on the idle way, both arrow endpoints and the compiler's live set.

[Compiler controls](arm-controls.json) include the break, read after the join, either side of a guard drop, both match orders, the idle arm and conflicting use on the other arm. All 21 agreed, 12 accepted. All numbers for the rejected variants above come from [the retained trials](trials.json). On 56l, the 49-rule reader saw 552 findings in 292 programs, down from 581 in 310. The 43 certainty changes fell to 15. Reported drop contradictions increased from seven to eight. The additional report, `inline/guard_attempt_by_value_or_unmatched`, has identical claims on both versions. The newly joined stroke takes the place of a waiting line and an active side line. At point 25 one input (20) moved the entire value and another (60) moved its payload. Neither owes a drop of the payload. I am retaining the disagreement about the combination of “may have moved” on the line and “nothing is dropped” at the exit.

The [346-program subset](mini-meetings.json) on 56m includes the six original overlaps of dots with different explanations and all six loose branch endings. Neither was found. One pair of identical dots remains for the two alternatives of a pattern. The [test of 330 meetings](mini-stroke-inputs.json) found no bad unions. The [additional scan for points off the line](mini-return-dots.json) flags five holder ends and one lender end among 125 branch returns. It includes holders that another write will invalidate and paths on which the same mark is also a write. Those flags are open.

Four of [eight direct comparisons](format-pairs.json) pass, up from one. These are `p3_1`, `p3_2`, `p3_4` and `p4_1`. The [guard comparison](brace-drops.json) accounts for every one of the five differences in `p4_3`. The loan ends with the guard at the compiler's drop site on either arm. The comparator moves the bindings but leaves both closing braces in place. The raw result stays in the table. `p4_2` still loses a stretch on an arm's entrance. `p3_3` and `p3_5` still differ in statement grouping and temporary visibility.

On 56m the plugin passed 186 tests with three ignored. The two stable packages passed 33 and 14. In the first 4,542 programs of the structural check, all 471 missing visits are restored and no stroke is past last use. The check found four incorrect connections. Three involved `?` in a condition. The fourth, `inline/review_guards_a_renamed_binding_keeps_the_stored_value_2`, had two loans ending on the same edge. On that edge `r` was both a lender and a holder. An arrow was connected to the wrong dot. The exact compiler probes still had the same 850 state and 31 wording disagreements as 55a.

## One occurrence per release, 56o

The lookup for the end of an arrow used the compiler node. Two returns can share that node. Each one now uses the identity of its release on that exit. The position of the transfer supplies the condition and next limit to both marks. The structural check now compares those limits too. At a join where a loan becomes uncertain, each path keeps its own inputs up to the start of the shared gap.

The three new tests cover two roles for one name, a branch inside a condition with `?`, and two lenders meeting at the brace. The plugin passed 189 tests with three ignored. The two stable packages passed 33 and 14. Of 4,542 programs in the inventory none had a structural error. The four incorrect connections are gone. The [event check](event-coverage.json) across all 4,706 pages also found zero errors. It had reported three differing conditions, three mismatched claims and three incorrect continuation limits on 56m. The exact probes are unchanged. Strict review got worse from 5,625 reports in 1,500 programs on 55a to 5,779 in 1,508 on 56o. Of these, reports about ending a loan rose from 293 to 439.

## Every changed page, 55a to 56o

I compared all 4,706 main inputs and the 55 small controls common to both versions. One control was added. [934 pages changed](arm-changes.json). All 934 changed the timeline, 906 changed the assertions, 16 changed the code panel and 14 changed the height. No compiler events, operations, decisions, releases, cleanup, edges or locations differed. [Replaying the eight edits](../../tools/arm_changes.py) in order from `4bf2d99d` to `a7636f9f` on all 934 pages reproduced both the original and final SVG and assertions exactly. The [per-page file](arm-changes.json.gz) retains every intermediate effect. Several changes can apply to one page.

[Strict review](arm-differences.json) added 381 reports and removed 227. I took the last edit that introduced each new mark or claim and the first that changed each old one. The [evidence for each report](arm-differences.json.gz) uses the text, mark and question, retaining duplicates.

| Edit in replay order | Pages touched | Added reports | Removed reports |
|---|---:|---:|---:|
| Scope of a moved binding | 177 | 0 | 3 |
| Position of a loop exit or end of scope | 73 | 79 | 34 |
| Written extent of the arm | 93 | 138 | 96 |
| Silent check that ends a loan | 33 | 1 | 24 |
| Destruction of a guard | 5 | 0 | 0 |
| End at the last position of the holder | 132 | 162 | 66 |
| Return to the parent lane | 21 | 0 | 0 |
| Close at the shared gap | 550 | 0 | 3 |
| Mark and claim identical | | 1 | 1 |

The largest difference is [ending a loan](return-reports.json). Of 260 new reports in 98 programs, 89 concern the holder, 81 the lender and 90 the arrow. The questions are about the place (84), paths (75), whether the loan continues (70) and where it ends (31). **All 277 cited causes have a matching rustc end.** On 267 there is also a way where that loan survives. The mark and the compiler cause start on different lines in 157 of the 277. A check that a loan ends on *some* path does not establish what belongs at one end of a sloping arrow. The [next step](../arm-forks/README.md) separates those two questions. The corresponding counts for the 179 retained reports are 224 matching ends, one with a condition still to check. There were 114 removals.

The destination of an operand accounts for 45 added reports and three removals. Of the additions, 43 come from loop exit or scope position. I kept `loop_break_destructure_init_1396` and the renamed binding in `inline/review_guards_a_renamed_binding_keeps_the_stored_value_2` for further examination. A pin has moved inside a multiline expression. The replay identifies the cause, without deciding whether a narrower position would be more accurate.

## Checks of the picture and text

* The [incoming states at 1,679 meetings](stroke-inputs.json) agreed. Of [4,734 stroke ends near a dot](meetings.json), 4,692 arrive there and 42 continue. There were no loose ends and no coincident dots with different words. The identical pair at the alternatives of one pattern remains.
* [Of 1,160 branch returns](return-dots.json), 126 have ends on different rows. Holder ends on a stroke went from 1,066 to 1,092, off a stroke from 84 to 58, with ten in a column with no stroke. The three lender ends off a stroke persisted. The [evidence on the affected paths](return-support.json) includes 49 holder ends with a later conflicting write.
* All 9,979 numeric deadlines have a mark. All [36 outside the raw span](assignment-ends.json) were at an assignment (25) or a jump (11). The three previously unexplained positions are gone. I inspected the labelled block, two loans at a join, two releases on one row, a shared stroke and the renamed binding. The [eight comparisons](format-pairs.json) still agree on four. The five raw differences on `p4_3` follow the compiler's [guard drops](brace-drops.json).
* The 49-rule reader went from 581 findings in 310 programs to 551 in 291. [Changes of certainty](certainty-changes.json) fell from 43 to 14. Each remaining one has a written choice and distinct checked paths. Findings about drop rose from seven to eight as on 56l. The 37-rule reader went from 412 in 230 to 368 in 196. Predictions rose from three to five with the wording of the flagged sentences unchanged. Both readers and the frozen strict count are retained.
