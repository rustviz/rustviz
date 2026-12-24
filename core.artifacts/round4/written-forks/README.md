# Written choices, run 54h

A qualification now has to name the choice that makes it necessary. That includes a conditional scope or drop, a line with a possibly empty binding, and a possible event or restriction after the end of a loan. The ordinary claim that goes to the reader still has its boolean. The drawing carries the fork that produced it, with the byte range in the program, the basic block and two distinct edges. A first and a later visit to a loop header can use different incoming edges. The other forks have two successors.

## What counts as another way through the program

The checker keeps the paths it uses for initialization, including the imaginary paths for patterns. Unwinding and cancellation of a suspended computation cannot supply another arrival. A drop in elaborated MIR supplies evidence of a destructor and its place. The certainty that it still has a value comes from the checker at that exit. In `rare/condition_checked_before_cleanup` the literal `true` does not let the learner use `v` after the `if`. The inserted use gets E0381.

The drawing records what happened on the actual paths through a column. When there is a normal continuation, a path ending in a panic cannot turn a certain end of a borrow into a possible one. A written operand that occurs only on the failure path is still shown. If an entire arm diverges, its own rows describe visits to that arm.

- The time the borrow ends in `book/c4_11_array_slice` is certain at the assertion. The controls also cover `book/c15_03_ref_deref`, `book/c13_10_iter_next` and `book/c13_06_iter_map_collect`.
- In `rare/argument_of_failing_operation` the first `drop(s)` on L2 is conditional. The second on L3 is certain. With the same calls on their own rows both are certain on the paths that reach them. On L13 the borrow of `s` for the failure message is possible. On L17 the checker sees both paths through `debug_assert!`.
- In `rare/argument_to_pattern_in_macro` the argument containing the pattern and the definition containing the `if let` have different source locations. The caller's token identifies the test. The witness points to the written condition.

[The compiler controls](scope-controls.json) include a variable initialized inside a macro. The next use is accepted for `assert!` and rejected with E0381 for `debug_assert!`. The two programs with a move inside a failure message can also move the value on the continuation. A [separate check of 34 pages](control-forks.json) found 20 proofs on configuration switches. The check looks for the compiler's own `cfg` span on the tested operand. It never chooses an edge from the current value of that operand.

[The backward event check](event-coverage.json) asks separately whether the operation can be reached and avoided. It starts at the normal exits of the visit, looking at the raw terminating instruction. It checks the opposite domain for every operand marked as occurring only on a failing path. [The qualification check](uncertainty.json) reads the actual text on the SVG and the independent MIR successors, compares the source bytes and checks that the two edges are different and reachable. It also rejects equal edges and an empty byte range. These checks establish different things. A pair of distinct edges by itself does not prove the truth of a particular statement about ownership.

## Parts without their own columns

For a surviving field with no dot the owner can give the field's type. For several parts with conditional destruction, the checker compares their presence and absence on the paths into the exit, including the predecessors of mixed inputs. A different fate on one path prevents a single statement about the owner. Different members of the same instruction cannot count as separate paths into the same scope end.

In `rare/guard_keeps_the_only_payload` the accepted guard moves the only String and the rejected guard leaves it in `o`. The last dot on `o` has a hollow triangle and says “o goes out of scope. If it still has its value, that is dropped here.” In `early_return_field_1141` the early return on L36 moves `w.name`. The surviving String belongs to the same conditional exit as `w`. The dot says “w may go out of scope here. If it does, its String is dropped.”

[The paired census](part-outcomes.json) follows the original 198 hidden parts by body, elaborated block, operation and exact projection. [The individual results](part-outcomes.json.gz) include the marks, remaining siblings, places and exits. The comparison on all 4,706 files found 149 explained and 49 still hidden. There were 29 in tuples, 12 in arrays, 3 in `BTree`, 2 in `E`, 1 in `P` and 2 in `Out`. In `break_field_out_1280::nested` at L39 two remaining unnamed fields of the same type drop on the break. The latter pair is certain on that exit. I left both out while checking how to refer to them unambiguously with the existing sentences.

## Outside the page suite

The first release trial left out three functions in the enum-alias UI program. The pattern span fix above recovered the program. The [new run](release/summary.md) drew 13,930 of 13,934 accepted programs. Four exceeded the existing work limit. Across 26,009 inputs, ten separate rustc failures are outside the accepted count. The [complete status table](release/draw.tsv.gz) and [repeat of the fourteen exceptional inputs](release/confirm.tsv.gz) keep those categories separate. The status of the recheck command is nonzero because it includes compiler failures. No example program was executed.

## Results

All 4,706 main pages and 54 additional programs rendered. The seven structural checks found no failures on 4,540 programs. The release build and the stable words and page packages use the same definitions of reasons. The plugin tests passed 179 with three audit tests ignored, and the stable packages passed 33 and 14.

[The independent backward search](event-coverage.json) checked 44,843 unprojected scope statements. It found 42 events on 27 pages where a failing path would have weakened a normal continuation. It found 18 on 11 pages that occurred only on a failing path. These are counts of operations within columns. One operation can explain several SVG elements.

The [reverse drop census](drop-census.json) finds 13,383 explanations. There are two further hidden cases, both in `or_pattern_three_places`, giving 51 across 27 programs. The first tuple pattern matches any value. The checker still considers alternatives that move the second or third field instead. Separate insertions of `let _ = &t.0;`, `let _ = &t.1;` and `let _ = &t.2;` each give E0382. All 19 [controls](scope-controls.json) agreed. In the [forward drop check](drop-paths.json) the change from 1,395 to 1,119 is a loss of separate part events. The census follows the drop even when the owner's mark now gives its reason.

The [strict review](results.json) fell from 5,633 in 1,505 programs to 5,615 in 1,501. Raw contradictions fell from 9,872 to 9,853, confirmations rose from 399,240 to 399,748 and undecided questions rose from 1,800 to 1,861. The [37-rule comparison](reader-delta.md) fell from 415 to 412 and reached more programs, 222 to 230. It found 7 apparent contradictions between drops and line states, down from 20. Its move-line warnings rose from 63 to 69. Its prediction disagreements rose from 1 to 3. The 43 changes in certainty beside the same apparent path are still open.

The [numeric deadline check](deadlines.json) found a corresponding release on every path for all 9,943 line numbers. There are still 25 outside the release span in seven programs. The test also records 1,188 at a position other than the start of the span. The next comparison is about the connection between compiler points and the positions of these marks.

The [raw lifetime audit](visible-temps.json) has three kinds of flags. All 1,522 individual flags have [binding, dereference, capture or iterator evidence](guard-alias.json). The original flags are retained. [The changed source files](lineage.tsv) have 181 nonblank lines removed or rewritten and 999 added or rewritten. This includes tests.

[The SVG check](uncertainty.json) found 17,786 qualified texts on 2,132 pages. None lacked evidence. There were 21,970 witnesses including qualifications in compound marks. The independent check rejected every mutation to equal edges or an empty range. Of the qualified texts, 11,024 point to `if`, 2,089 to `&&`, 1,767 to `match`, 978 to guards, 658 to or-patterns, 589 to `let ... else`, 255 to `for`, 160 to `?`, 157 to `while`, 106 to `||`, 50 to `loop` and 23 to a macro. The counts of macro proofs, which include more than one reason for a mark, split into 13 configuration switches and 12 failure arguments.

[The 49-rule comparison](reader2-delta.md) fell from 597 in 316 programs to 580 in 310. The drop and move changes match the first reader. Warnings about a loan with no matching end rose from 2 to 4. Type objections fell from 95 to 83. [The path review](reader-paths.json) lists 84 findings and 90 insertion trials. Four cases need further work, up from one. They concern `state` and `old` after `replace` and two scope ends on `p` in `issue_1909_review_drop`. The [changes in claims](claim-changes.json.gz) cover 503 inputs. The [code panel](code-changes.json) lost 81 function spans on assertions whose generated failure call no longer supplies a continuation. Six occurrences of `inner` gained links to their column.

## Order and line breaks

[None of the eight pairs agrees yet](format-pairs.json). The five layout changes still affect a `for` header, the last line number, short-circuit arrows, a drop in a loop and a temporary. The three swaps still change a borrow return, the initial stretch of a branch and the certainty of a mark. [The extra comparisons](extra-pairs.json) differ on deadlines around a block and on line counts before merging adjacent stretches. The latter comparison agrees after merging. In the early return example the dot still says only “value goes out of scope.”
