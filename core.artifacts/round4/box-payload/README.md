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

With `RV3_ISSUES_STRICT=1`, the [14 affected issue cases](scope/issue-report.txt) stop in `load_facts`. That test expects versions 1 through 6 of the old fact format. The plugin writes the checker's inventory and the column identities without a version. Zero assertions ran in this strict invocation. The coordinator's round on `8f55f5301` reports the suite green. I have asked about the difference and left the shared tests intact.

Running the same strict check with the previous build, `03256c4a3`, produced the identical error report. I saved both sets with `RV3_FACTS_SAVE`. Each pair of files is byte-for-byte identical. [The sizes and SHA-256 hashes](scope/issue-inventories.json) cover all 14 pairs.
