# What a rejected insertion tells us

One use in `learner/iter_held_while_pushing` needs a closer look on 57b. Before L15 the page says that `done` owns a vector. Moving `done` at this point needs the references inside it. Rustc rejects the move even when that branch has no continuation. E0505 names `queue`, blames its move on L14 and points back to the new use of `done` on L15. The program with no insertion is legal. This is a case that a primary span or variable name test alone misses.

[The supplied reader](reader4-stats.json) reports [269 findings in 151 programs](reader4-findings.jsonl.gz) across all 4,706 pages. It checked 73,444 type pairs, 22,947 Copy claims, 3,163 reference targets and 6,259 holders. Of 262,177 eligible predictions it requested a stratified sample of 41,000 in 3,641 programs, skipped 813, and disputed 48 of 40,187. All 48 are among the 1,783 tested inside closures. The other 221 findings are separate from that experiment. This reader has different rules from the two earlier runs on these pages.

| Test of compiler behavior | Agree | Disagree | Other |
|---|---:|---:|---:|
| Supplied reader | 40,139 | 48 | 813 |
| Include a new error elsewhere naming this variable | 37,998 | 2,983 | 19 |
| Check the direction of each claim | 40,940 | 7 | 53 |

Of the 2,983 discrepancies in the second row, 2,976 accept the inserted operation when no later statement can be reached on that path. In the opposite direction, 5,415 probes of mutable loans and 2,910 of immutable loans failed at the inserted use but succeeded when the path ended there. A continuing use can be necessary for a loan to be in force.

The seven disagreements in the last row include six in closures and the vector above. Forty-nine errors remain unresolved by this rule. Four additional compiler processes were interrupted on `no_crash/type_ever_larger`. They count separately even though the diagnostics table groups all four under baseline unavailable.

## Three tests on the same sample

1. [The supplied reader](reader4-summary.txt) asks whether rustc blames the new use. It has its own exclusions for later iterations and unsupported operations, and its own second test for a suppressed move error.
2. [All new diagnostics](prediction.json) also count a refusal on another row that names the variable or its place. A move of a perfectly usable String can break a later read of it. A name alone cannot answer whether the String had a value at the insertion.
3. [Both directions](directions.json) keep the original continuation to test an active loan. To check what value reaches the point, a separate copy puts the use in `if false { … loop {} }`. That stops a new move from breaking a later read. A primary borrow error on the insertion counts. So does an error with a secondary span on that use and a primary span at an earlier conflict. The earlier error may name the lender instead of the reference being tested. Other refusals stay open.

[Every request](prediction-cases.jsonl.gz) records the prediction, operation and mark. Where the unchanged program or an empty insertion fails, the corresponding test stays unavailable. [The exceptional cases](directions-review.json.gz) preserve the original answers for further inspection.

## What a probe can prove

[The four small controls](controls.json) include an intentionally wrong prediction, which the observer must flag. [The twelve cause controls](causes.json) cover conflicts before a reference use, a move, a mutable loan, reservation, a shared return lifetime and a possibly initialized immutable binding. While a push is being evaluated a read succeeds and a nested write fails. Both work on the branch that avoids the push. Giving the second input an independent lifetime allows moving that input while the first remains restricted. The function body is identical in both copies. A single refusal would miss the reason. Reassignment of the immutable binding fails on both probes if a preceding arm could have initialized it. It works on both when there was no earlier write.

[Commands and reader identity](../../../reader-check/README.md) are separate from the product.

## Recompile the disputed uses

[The replay](direction-replay.json) covers 58 distinct uses in 30 programs. These are the union of all 48 objections in the independent reader, the seven differences and the 49 unresolved in the third row. [The evidence per use](direction-replay.json.gz) includes a control which inserts an empty statement.

* In 44 cases the insertion changed the MIR capture field or closure receiver. These include all six closure disagreements from checking both directions. The new program asks the enclosing function to provide a different closure.
* In four cases both insertions give E0525. Rustc requires `Fn` and names the inserted use that would require `FnOnce` or `FnMut` instead. The primary span is on the closure.
* Nine attempts to move a `ManuallyDrop` with `drop` hit the `undropped_manually_drops` lint. The same transfers into a fresh binding all compile.
* The remaining disagreement is `done` before L15. [34 controls](collection.json) compare both sides of the move of `queue`. On the original, taking the length, borrowing the vector, moving it to a fresh variable and passing it to `drop` are legal before the move. All four give E0505 afterwards, even on a branch with no continuation. Removing the pushes, with the vector type unchanged, makes all eight refusals disappear. The conflict depends on the stored references.

[Four retries](interruptions.json) confirmed that the unchanged `type_ever_larger` compiles. Each insertion exceeded a separate 25 second compiler limit. Keeping the identical use and replacing `Box<Nest<(T, T)>>` with `Box<Nest<T>>` gives a borrow or move error at each of the four uses. Those are controls on a different type. The four original questions remain open.
