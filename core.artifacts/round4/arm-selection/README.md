# Entering an arm after its guard

On the [narrow match](guard.png), the borrow used to test `s.len() < 3` has finished by the time `continue` is reached. The former page carried a temporary for that borrow into the arm. After selecting the arm, the compiler moves the payload into `s`, then drops that binding on the way out. There is no move of the payload on the `None` path.

## The entrance

With a bare transfer, the compiler may leave no instruction with the span of the statement. The previous entrance of this arm was the test itself, bb15[2]. The new entrance is after the move, bb16[6]. On the `None` path it is the **incoming edge** from bb8[5] to bb25[0]. Another edge from bb24[2] reaches the same cleanup after dropping the string. The latter edge does not enter `None`. See the [binding example](entry.png) and the [shared loop exit](both.png).

The source table relates each pattern to its incoming test outcomes. The outcome after a failed guard leads to the next candidate. Several alternatives can belong to the same candidate. A block without a body instruction gets a boundary after the tests, binding stores and their temporaries on the selected way. The compiler can also share a cleanup between a moved and a surviving enum payload. For the latter the checker retains which discriminant was tested on each path of the drop analysis. A new write forgets the tests on the old value. The [guarded Err](result.png) used to stop at a missing witness for a conditional drop.

## Verification on 58n

The [insertion test](../../tools/operations.py) puts a dummy statement at each AST boundary. It compares the unmarked and marked compiler graphs, including spans, instruction kinds, operands, flow at the back of a loop and the ordinal of a switch outcome. It checks the exact point **and** the set of incoming edges. A boundary absent from both versions counts separately. An imaginary edge cannot execute the inserted instruction.

In a shared tail the marker itself can add a jump. For a split we require an empty `Goto` after the marker with one predecessor, one successor and an existing join as destination. We also recompile the insertions separately and require the same point and outcomes as with all markers together. [All 80 planted errors](selections.json) were rejected, including exchanges of two edges of a switch that lead to the same point.

| Inputs | Files | Executable boundaries | Absent in both | Previous exact matches |
|---|---:|---:|---:|---:|
| Written and reader tests | 4,706 | 61,080 | 1,938 | |
| Extra controls | 59 | 487 | 13 | |
| Guards and both spellings of p3_5 | 78 | 450 | 78 | 430 |
| Different pattern and guard forms | 674 | 4,552 | 621 | 4,250 |
| Following candidate | 492 | 2,396 | 729 | 2,158 |
| Loop exits | 412 | 2,004 | 420 | 1,848 |
| Alternatives in the same pattern | 256 | 1,832 | 280 | 1,576 |
| All | 6,677 | 72,801 | 4,079 | |

[All executable boundaries](marker-entries.json) agree. The previous version, 57d, with the same diagnostic export, missed 777 points and selected 195 wrong points or edges in the five new sets. The new version agrees at all 11,234. There are [records for each file](selections.jsonl.gz). Early trials counted imaginary edges, treated two alternatives of one pattern as separate candidates and missed seven `let else` entrances. The declaration end now comes from HIR.

For the five new sets all 1,910 generated programs draw. The two supplied spellings are in the [separate pair check](format-pairs.json). Of the generated pages, 18, 290, 238, 140 and 256 respectively changed. A further 24 in the second set no longer fail on guarded `Result` drops.

[66 compiler runs](controls.json) gave 43 acceptances and 23 refusals. Neither spelling permits moving `s` in the guard. Both permit it inside the selected body and reject `drop(item)` there with E0382. On the `None` path `drop(item)` is accepted. The copies of the `Result` example demonstrate that even matching `Err(y)` after the match is refused when `Ok(t)` moves the string, and allowed when `Ok(ref t)` borrows it.

All five sets passed the stroke and SVG checks. The [independent event check](generated/success/event-coverage.json) raised **two objections** on `same_1_2_0` and `same_1_2_1`. It expects an initialized payload on every predecessor. The [compiler records](guarded-parts.json) and [separate check](../../tools/selected_parts.py) show the empty variant on the 10 to 18 edge. The owner is initialized and has nothing inside it on that edge. On the 15 to 18 edge the payload is initialized too. The dot says the `Option` is dropped. The separate check requires the whole subject, tests the guard on the drop after elaboration and rejects exchanging the discriminants. The original findings stand in the file.

[Comparing all 4,764 old pages](selection-changes.json) found no change in height, code, timeline or claims. Nine bodies have changed arm memberships in the diagnostic table. With the added control there are 4,765 pages. 196 active plugin tests passed and three were ignored. The [853 state and 31 wording disagreements](probe-counts.json) are unchanged. The readers still report [364 findings in 195 programs](reader-delta.md) and [551 in 291](reader2-delta.md). The strict checks remain at 5,787 in 1,541 and [2,986 in 1,172](review9.json).

Five of the eight formatting pairs agree directly. The temporary has gone on p3_5, but `s₂` still has possible events on the wide page and certain ones on the narrow page. The latter has two braced statement boundaries. p3_3 still has two caller arrows. The [brace drops](brace-drops.json) still explain p4_3.

## Repeating the checks

Use the pinned nightly in one Steve allocation. `PAIRS` is the directory of the formatted examples, `WORK` a scratch directory and `NEW` the current driver. Generate the five directories once. The loop below uses the current version. Repeat for 57d after copying the diagnostic file `src/checker/inventory/borders.rs` into a separate 57d tree and building it. Keep failed checks on 57d, including the 24 failures to draw. The report takes both versions' output and the trial archives.

```sh
python3 -IB core.artifacts/tools/selection_samples.py "$WORK/copies" "$PAIRS/sources.json"
for spec in guards:markers extension:extended success:chosen loops:circuits alternatives:alts
do
    kind=${spec%:*}
    src="$WORK/copies/$kind"
    python3 -IB core.artifacts/tools/operations.py "$WORK/${spec#*:}-58n" "$src/sources.json" "$NEW"
    python3 -IB core.artifacts/tools/pages.py "$WORK/$kind-draw-58n" --checks --suite "$src" --driver "$NEW"
done
python3 -IB core.artifacts/tools/selection_splits.py "$WORK/split-checks" "$WORK/copies/loops/sources.json" "$NEW"
python3 -IB core.artifacts/tools/selection_controls.py "$PAIRS/sources.json" "$WORK/copies/extension/res_1_1_jumper.rs" "$WORK/controls.json"
python3 -IB core.artifacts/tools/event_coverage.py "$WORK/success-draw-58n"
python3 -IB core.artifacts/tools/selected_parts.py "$WORK/success-draw-58n" "$WORK"
```
