# What leaves the Box

Moving `*b` takes its value out of the Box. The allocator still has work to do. A call on the empty Box in rustc's elaborated MIR proves that the allocation will be freed. It cannot by itself show that a value is still inside.

## Before

The [main census](before/main/box-summary.json) on `03256c4a3` finds 235 explicit calls to the Box destructor on normal paths on 119 programs. It includes calls to the outer and inner Box separately. Other intact Boxes can be dropped with a single ordinary Drop. There is [one additional explicit call](before/extra/box-summary.json), with a field move. [The focused set](before/focus/box-summary.json) combines the 120 pages with these calls and two controls with a whole Box. [The two new pages](before/examples/box-summary.json) add 16 functions exercising intact, empty and refilled Boxes, patterns, separate exits, two layers of Box, a Box in a field and a field inside a Box.

| Main compiler evidence at the original drop site | Scope | Replacement | Of these, with a separate drop of contents |
| --- | ---: | ---: | ---: |
| Dereference missing on all inputs | 70 | 19 | 0 |
| Dereference present on some inputs | 30 | 9 | 39 |
| Field changed | 90 | 3 | 54 |
| Missing whole contents and fields | 7 | 0 | 3 |
| Box itself missing on some inputs | 5 | 0 | 2 |
| No missing move path | 2 | 0 | 1 |

These are counts of blocks. Rustc can send several exits through one block. A value present on only some inputs at that block can still be certainly present on one return and certainly absent on another. A move inside a nested Box is also a change below the outer Box.

[The census](../../tools/box_payloads.py) uses the reverse drop check as its index. It independently matches the receiver of each deallocation in the compiler dump, records initialization of its move paths and collects the separate drops under it. [The main records](before/main/box-calls.json.gz) include both the source moves and the old captions.

[The compiler probes](../../tools/box_probes.py) make one insertion at a time, compiling only to metadata. [Of 67 insertions](before/examples/box-probes.json), rustc accepted 21 and refused 46 with E0382, each with a primary span inside the insertion and a prior move span. In `refilled`, moving `b` before the store also prevents the later store. The first check expected a single diagnostic. The revised check requires a second error to point both at its own later use and back to the inserted move. Two extra reference probes confirm the state just before that store.

## Whole payloads on scope exit

`let s = *b;` now leaves [an empty Box](scope/pic-0.png). On line 5 the dot says “b goes out of scope. The value inside b moved on L3, so it owns nothing to drop.” It has no triangle. [An intact Box](scope/pic-1.png) keeps a filled triangle. This also works for [a pattern](scope/pic-2.png), [one of two exits](scope/pic-3.png), [a move on one arm](scope/control-0.png), [moves on both arms](scope/control-1.png), [a refill](scope/control-2.png) and [a Box in a field](scope/control-3.png).

The checker keeps the unconditional method call on the allocation. It separately asks what is left on the dereference move path at this entrance. A move must consume the payload and reach the exit without a refill. A conditional drop needs a surviving drop instruction for the payload, a move out of it and opposite inputs to a branch. Nested deallocations can share a single payload. The same outcome also supplies the subject of the mark for the end of storage. Words and approved forms are unchanged.

[The replay](../../tools/box_exits.py) walks the independent compiler dump from the entry, tracking the last move or store on the move path, the selected exit and both successors of a branch. It compares the exact operand, the printed move lines, the claim, the tooltip and the actual polygon in the SVG. [The reverse comparison](../../tools/box_reverse.py) links each lost positive drop report back to its move. Neither changes a verdict in the old checks.

### All marks and compiler checks

The [main comparison](scope/mark-pairs.json) drew all 4,706 programs with 582,968 marks in each version. Of these 582,868 were identical. **Only 100 scope dots on 59 pages changed**, 72 to explain a move and 28 to explain a conditional drop. The [73 additional pages](scope/extra/mark-pairs.json) kept all 9,055 marks. The [focused set](scope/focus/mark-pairs.json) includes all 100 changes. On [the controls](scope/examples/mark-pairs.json) nine of 706 marks changed. No raw rustc record, source panel or height changed.

[The main replay](scope/box-exits.json) checks the 100 marks, with [routes and moves](scope/box-exits.json.gz) for each. One arm of the proof of `inline/tooltip_component_certainty_boxed_tail_after_arm_drop` goes from block 3 to 17 via a pattern's imaginary edge. The first pass using only ordinary successors found this difference. The replay separately checks that edge in rustc's checked graph and establishes both outcomes on ordinary paths. The switch in block 2 reaches 17 with the value still present, or 3 and subsequently 11 or 12 with the contents moved. The exported choice identifies the same written `if let`. [The controls](scope/examples/box-exits.json) also verify the several moves and the whole and empty outcomes of a single binding.

The [reverse drop count](scope/drop-census.json) went from 13,231 to 13,156 of the 14,001 normal records. [Every decrease](scope/box-reverse.json) has an explanation. There are 71 calls on allocations whose dot now explains a move. In two programs, `known_bugs/1699_try_projected_place` and `rv3_facts_review_1850`, a shared drop ladder still has the positive explanation on the full exit and a move on the empty exit. This changes two allocation and two payload records to “some entrances only”. The additional set still has 236 of 272. The controls went from 24 to 18 of 29. The [903 main](scope/drop-paths.json) and [36 additional](scope/extra/drop-paths.json) occurrence checks have no error.

### The frozen review

[Raw counts](scope/truth-all.json) are 312,401 confirmations on 4,705 programs, 12,562 contradictions on 2,762 and 2,486 undecided questions on 1,011. [The 93 removed objections](scope/strict-changes.json) and six removed undecided questions concern the old drop captions. One more scope question is confirmed. The judge cannot decide the 100 new explanations. It marks 62 `PartMoved` claims unread, leaving 904 unread in all. Another ten are inside an early-exit clause. The other 28 are conditional. One program remains unchecked, `no_crash/type_names_itself`.

[All objections replayed](scope/trace-replay.json). The matched count is 10,773 on 2,333 programs and the frozen count 10,173 on 2,183. The [six-rule review](scope/review6.json) leaves 8,710 on 1,999 and the [ninth review](scope/review9.json) leaves 5,849 on 1,614. Both reviews fell by 21. The ninth review detected all 27,359 errors it planted. It asked the old allocation question 61 times, down from 133, so it planted 360 fewer errors.

[The separate allocation check](../../tools/box_allocation.py) re-asks all 133 original allocation questions against the current compiler dump. [All 133 still have identical evidence](scope/box-allocation.json). It caught all 665 planted errors, including a fabricated path around the destructor. Those checks overlap the frozen review and are reported separately. The new replay also rejected all 300 changes to these main marks and 27 to controls.

The [cross-column findings](scope/neighbours.json) stayed identical on all four sets. Chromium reached [10,075 groups](scope/focus.browser.json) and [398 on controls](scope/examples.browser.json) with no mismatch. All 330 active unit tests passed, with three ignored. Clippy passed the repository's iteration checks and `drawing_routes::a_full_box_has_a_triangle_and_an_emptied_one_none` passed. The latter inspects the triangles on both the full and empty example.

### A test that does not reach the assertions

With `RV3_ISSUES_STRICT=1`, the [14 affected issue cases](scope/issue-report.txt) stop in `load_facts`. That test expects versions 1 through 6 of the old fact format. The plugin writes the checker's inventory and the column identities without a version. Zero assertions ran in this strict invocation. The coordinator confirmed in note 126 that the round on `8f55f5301` ran without strict mode and also checked no assertions. The test port is with the other session. The shared tests are untouched.

Running the same strict check with the previous build, `03256c4a3`, produced the identical error report. I saved both sets with `RV3_FACTS_SAVE`. Each pair of files is byte-for-byte identical. [The sizes and SHA-256 hashes](scope/issue-inventories.json) cover all 14 pairs.

## Moving a field out of a Box

[Moving `b.name` on one branch](fields/part-0.png) now gives the field an open triangle. [The other field](fields/part-1.png) still has a value to drop. When [the sole field has moved](fields/part-2.png) or [both fields have moved](fields/members-3.png), the owner has no triangle. In [a Box inside a record](fields/part-3.png) the only unmentioned surviving field is a String. It has its drop on the record's dot.

The checker identifies the dereference path behind each explicit allocation cleanup. For a tuple or struct with a field move, the allocation stays in the table. Each surviving field's instruction is checked on the same entrance as the outer cleanup. A field can have a column of its own, share the parent's dot with another member or supply the one surviving drop on the parent.

The [first experiment](trials/c-parts.json) tried this on whole-value glue alongside field instructions. In two programs tracking the prefix alone gave a different answer for the value as a whole. The [next trial](trials/e-marks.json) left two conditional drops without a direct explanation. One is the first element of an array alongside a disjoint range. The other is a field of a guarded enum variant. This change is limited to disjoint struct and tuple fields. An array needs a range proof and an enum needs its tag.

An [early return](fields/part-5.png) still has its own branch. In [one trial](trials/d-lane.png) the owner's stroke continued past the early return. A real cleanup controls the shape of that branch even when the box has no drop triangle. The compiler outcome controls the triangle. A unit test checks both lanes and each field's two outcomes. Compare [the earlier drawing](trials/b-lane.png).

### Every field and entrance

[The replay](../../tools/box_parts.py) starts at the entry of the body, tracks the latest move or initialization and checks the actual field dropped in rustc's elaborated MIR. A sibling that the source never mentions can lack its own move path. In that case its nearest tracked ancestor has to survive. [The page check](../../tools/box_part_marks.py) follows the place, entrance and block to the exact cause, printed noun and claim and the triangle in the final SVG. It tries removing the claim, changing the printed type, reversing the certainty and substituting a different expected type.

In `inline/drop_order_partial_or_whole_move_keeps_the_payload_guard` the pattern has an imaginary edge from block 2 to 1. The replay requires both checked outcomes there. It also proves opposite outcomes on ordinary paths, through 0, 1, 4, 9, 3, 12 with the field present and 0, 2, 5, 6, 7, 12 with the field gone.

[Two siblings of the same type](fields/part-4.png) exposed one more issue, resolved [in the next change](../owned-fields/README.md). The only written field is `chest.1`. Two distinct String drops reach the owner at blocks 0 and 10. Both have their own cause. Their identical wording appears once. The reader cannot tell how many Strings remain from the sentence alone. In note 126, the coordinator confirmed that kind 15 can name these fields directly.

### All changes to the main drawings

[The comparison](fields/mark-pairs.json) drew all 4,706 programs. Of 582,968 marks, 582,876 stayed identical. Only 92 dots on 42 pages changed, 71 with new text, 21 with their old text and updated causes. No raw compiler records, other marks, source panels or heights changed. Of 54 triangle changes, 46 filled triangles went away, seven became conditional and one appeared for the String left in `h.inner`. The [73 extra pages](fields/extra/mark-pairs.json) had three dot changes out of 9,055 marks, all in `box_branch_field`. One triangle became conditional.

The [frozen reader](fields/truth-all.json) leaves 312,401 confirmed on 4,705 programs, 12,510 contradicted on 2,751 and 2,493 undecided on 1,014. The 904 unread fragments on 510 programs and the one unchecked program remain. [The detailed comparison](fields/strict-changes.json) finds 70 removed objections, 18 new ones and seven new undecided questions.

[All 25 new questions](fields/box-part-review.json) have the exact field and drop block. The 16 objections about partial moves see the owner as partially empty. The remaining String or Token is the part being dropped. The two path objections concern a [return on line 50](fields/jump-0.png) and a [break on line 84](fields/jump-1.png). The drop is on the departing branch. The two statements also have a way to continue, which has its own exit. The seven undecided cases have a field move on one way and an initialized field on the other.

All 12,510 objections replayed. The matched count is 10,721 on 2,322 programs, the frozen count 10,121 on 2,169, the [six-rule count](fields/review6.json) 8,713 on 2,002 and the [ninth count](fields/review9.json) 5,852 on 1,618. Both reviews have **three more disputes**. The raw count fell by 52, but the allocation rule now removes only six objections, down from 61. The ninth review caught all 27,084 planted errors, 275 fewer than before.

[Rechecking all 133 original calls](fields/box-allocation.json) still detects 665 changes. The [65 main allocation records](fields/box-parts.json) include 28 with no field drops. Counting a field once per entrance regardless of the depth of nested Boxes gives [36 surviving drops](fields/box-part-marks.json), 29 definite and seven conditional. Seventeen have their own field dots, 17 are the sole surviving drop shown on an owner, and two share the dot on `chest`. The check rejected 144 altered captions or claims. The [additional set](fields/extra/box-part-marks.json) has two drops with eight rejected changes, and [the controls](fields/examples/box-part-marks.json) have three drops with 12 rejected changes.

The [original reverse count](fields/drop-census.json) falls by 60 to 13,096 of 14,001. [Of 64 changed records](fields/box-part-review.json), 45 no longer name an allocation, 15 move to field columns that the old census does not index, and two members reach `chest` with a direct explanation but lack one on the enclosing allocations. Two records gain an explanation for the unmentioned sibling in `h.inner`. The additional set stays at 236 of 272. The controls fall from 18 to 11 of 29, with four empty allocation explanations removed and three drops on the fields. All [905 main](fields/drop-paths.json) and [36 additional](fields/extra/drop-paths.json) occurrence checks passed.

[Neighbour findings](fields/neighbours.json) stay identical at 583 main and 13 extra. The neighbour reader leaves 117,007 main tooltip fragments unparsed, 52 fewer, with one more distinct fragment. The browser checked [10,075 hover groups](fields/focus.browser.json) and [398 on controls](fields/examples.browser.json) with no mismatch. All 332 active unit tests passed with three ignored. Clippy's iteration checks and the full and empty Box drawing regression passed.

The two damage tests passed. [The independent drawing readers](fields/geometry.json) still exit with findings. The 122 focused pages had 2,198 drawing findings before and after. The route reader went from 932 to 929. It lost three objections to filled triangles and added none. The controls kept 31 and 22 findings. The readers detected all 519 drawing and 80 route alterations on each side.

The [following comparison](../owned-fields/README.md) gives each surviving unmentioned field its own name on the owner dot, including both fields of `chest`.
