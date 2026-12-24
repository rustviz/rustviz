# RustViz core

## Current answer

The new core draws all 127 Book programs. All 4,486 programs in `rustviz-plugin/tests` and 220 reader programs gave two parseable SVG panels on the first full render. The old `facts` and `account` trees have been deleted. There are still conflicts with rustc on the lines. A successful render and a good explanation are separate results.

## How to follow one mark

1. `rustviz-plugin/src/checker` reads the body, its borrow set, constraints, dataflow, types and source. It relates a use of a place to its MIR point, operand number and incoming edge. It follows a reference through a store and asks about drops after rustc elaborates them. Each body gets one table.
2. `rustviz-plugin/src/drawing` puts these entries in a ledger. It checks the inventory against the compiler accesses before splitting out hidden entries. `ledger.rs` says how to draw each fact. A passage has two ends. A stretch is one state or a wait for another arm. A condition belongs to an event.
3. `rustviz-plugin/words` prints captions. It has no compiler dependency. The data read by the independent judge and the words come from the same value. A test compares all 57 templates in the agreed 22 kinds with `wordings.md`.

## Evidence so far

- The count scripts are unchanged. [At the start](core.artifacts/baseline-counts.txt) and [at cutover](core.artifacts/cutover-counts.txt) use the same names and patterns. The scripts look for the old paths, so a zero for a deleted folder tells little about its replacement. The separate words crate also needs counting.
- [Six structural properties](core.artifacts/structure/fourth.json) hold on the drawing model before layout on all 4,486 programs. They cover missing or unmatched transfers and arrow ends, events and dots, line endpoints and gaps, states per stretch and call signs. 34,120 calls have signs in this model, 22,564 have only hidden transfers and 1,443 exchange no values. The check treats 6,703 starts, ends, forks, joins and changes as events witnessed by incident edges.
- [Rendered XML](core.artifacts/structure/pages1.json) covers 4,706 programs. This first count checked the panels and claim presence. It did not prove that all expected marks survived layout.
- [Rustc queries at inserted statements](core.artifacts/answers/first.json) are independent of the page. Of 712,580 questions the second point check agreed on 634,264 and disagreed on 1,123. 811 of the disagreements were moves inserted in loops that conflicted with themselves on a later pass. The [second classification](core.artifacts/answers/second-causes.json) keeps them in the count. Questions outside this comparison include diagnostics elsewhere, missing bindings and unreachable code.
- [Unchanged programs, first line check](core.artifacts/answers/lines-first.json) compares the actual strokes with rustc at the row below. 44,216 explicit restrictions agreed and 976 conflicted. The broader flags on the points chosen by the drawing disagreed 4,330 times. 247 refused reads had no corresponding restriction in the words. These measures overlap.
- [Line checks by body, declaration and insertion point](core.artifacts/answers/lines.md) reduced 497 conflicts to 24. The raw comparison went from 1,223 through 1,049 to 576, including 552 about another body or declaration. The remaining 24 include seven cases where a reborrow restricts access through a reference and the binding itself can be reassigned.
- The coordinator's six strict patches applied to a separate copy. The worktree's `scripts/truth` is unchanged. [Translation](core.artifacts/strict/translation-first.json) uses only the page's claims. A holder and its limit become separate questions. On the [Book and reader programs](core.artifacts/strict/blind-book-read.txt) 30 changed claims were confirmed and 34 left undecided of 11,667 changes proved false. A confirmed sentence can still be wrong.
- On the [next full pass](core.artifacts/strict/programs5.json) the strict checker reported 436,954 confirmations, 12,861 contradictions and 15,553 undecided. That is up from 12,589 contradictions. The [blind test](core.artifacts/strict/blind5.txt) rejected 234,290 of 235,881 deliberately false changes, accepted 1,140 and left 451 undecided, missing 0.7% compared with 0.6% before. Both runs left out `type_names_itself` after E0391. That file stays in the drawing and no-crash tests.
- [Borrowed places](core.artifacts/structure/origins-first.json) are also compared by loan number to a separate dump of rustc's BorrowSet. Initially 1,632 claims in 371 programs had the wrong projection. These identifiers are unavailable to the strict checker's tests of English.
- The first release run found ten failures of rustc itself. Of the 13,934 inputs accepted by rustc, 13,922 were drawn. Seven exceeded a size limit, two took too long, two produced XML with control characters and one had an unmatched endpoint. All failures of the render were repeated before investigation. The target is at least 13,930 drawn with size as the only remaining limit.

All the source programs were compiled for analysis or rendering only. No example was executed.
