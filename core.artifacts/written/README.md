# Where a statement could run

The table and rustc agreed on the next instruction and the incoming edges for all 63,740 reachable markers. The comparison covers 4,706 programs. Each written operation has a check before it and an account of what follows it. There are 49,816 of each.

| Probe | Cases | Programs |
|---|---:|---:|
| Before an operation | 49,816 | 4,706 |
| After a statement, including a shared gap before its neighbour | 41,568 | 4,554 |
| In an empty block | 1,067 | 654 |
| Distinct positions in these three rows | 63,018 | 4,706 |
| Marker present, same point and same incoming edges | 61,080 | 4,706 |
| No reachable marker in the library build, no point in the table | 1,938 | 1,098 |
| Of the operations above, present only in test mode | 15 | 2 |
| After a final expression of type `()` | 2,757 | 1,651 |
| Of those, same point and same incoming edges | 2,660 | 1,622 |
| Of those, no reachable marker on either side | 97 | 61 |
| After a final expression with a different result | 5,491 | See the individual groups below |

The first [comparison](summary.json) starts at the parsed Rust statements and includes blocks parsed inside macro arguments. The table uses HIR, the compiler's representation after lowering, and MIR scopes, instructions and edges. The comparison inserts `let _ = 19065u32;` at source bytes independently of the table, including gaps on one line. It checks the whole graph of each original body against the copy. Removing the markers must restore every instruction's source bytes, operation, sequence of operand actions and successors. Switch outcomes are paired by their order in the compiler's target list. Four markers split an edge with an extra unconditional jump. The proof checks the jump, its one successor and the original incoming edge. A loop's back edge must skip the marker before the loop.

The primary build does not include functions with `#[test]`. The proof requires that the expanded crate really lacks the missing blocks and repeats the whole marker and identity check with `--test --emit=metadata`. All 15 statements had both markers there. No tests or source programs are run by this proof.

The [second comparison](endings.json) inserts a semicolon and a marker after a unit-valued final expression. The result now goes through a temporary. The comparison checks its storage, the unit write, unconditional jumps and the original control flow. It checks both sides of the join, including a single arriving edge on an arm and all arriving edges after a whole conditional. An implicit conversion may consume the unit after the marker. A negative control found a missed gap in `try_block_drops_1656` because the written expression had type `()` and its enclosing conversion returned `Option<()>`. The compiler now supplies the type of the expression itself. That case is in the positive comparison.

For the [5,491 remaining expressions](nonunit.json), copies with a following statement were compiled one at a time. Rustc rejected 5,266 in 2,332 programs. In 52 in 35 programs the altered block supplies `()` instead of the original value. In 173 there was no successor in the copy and no reachable marker, including 112 expressions of type `!` in 60 programs and 61 coerced results in 34 programs. A change to the block result cannot establish a gap in the original.

## What the checks catch

The first span-based comparison missed 573 points, selected 537 incorrectly and added two. Using the compiler's expression scopes and matching control transfers to their targets fixed these. The first separate check of final expressions with complete graph correspondence still found 109 placement errors. A loop being left can itself supply the enclosing block's result. A jump leaving the entire block cannot. The two cases now use the result write and its reachable exits.

All [three deliberately changed tables](planted.json) fail at both point and incoming edge. [The unmodified program](changes.rs) passes. Rustc accepts a new mutable borrow after the last use on one arm and gives E0502 at the sibling position. The call evaluating one tuple operand has no marker before it. A read before the move succeeds and the same read afterwards gives E0382.

## Repeat

Use the driver built with the operation table and the same `sources.json` as the page run. From the worktree, in one foreground Steve allocation with `TC` set to the toolchain's sysroot, run each of the following tools with `OUTPUT_DIRECTORY sources.json rv-plugin-driver`. Use the same new output directory for the four steps.

1. [operations.py](../tools/operations.py) records the original and marked graphs and checks the ordinary statement boundaries.
2. [end_markers.py](../tools/end_markers.py) checks the final unit expressions.
3. [nonunit.py](../tools/nonunit.py) checks the other final expressions.
4. [change_markers.py](../tools/change_markers.py) alters the proposed results and verifies detection.

These checks prove positions on this corpus. They cannot prove what a tooltip will say at a position.
