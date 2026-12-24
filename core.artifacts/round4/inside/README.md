# Between the operands

The [list example](self.png) moves `self` into `Box::new` on L8. A dashed stroke now leaves the move. On L109 of the [array example](shared.png) the loan of `b` is already in force while the next operand is evaluated. In both pictures the earlier page is above the new one.

57d takes the state after the instruction even when there is no gap for a separate statement. Before this change every stretch inside an expression used the style for an available value. The [new examples](mixed.png) show a mutable loan, a partial move and the reservation of a mutable method receiver. An operand boundary still has no hover promising a place to insert code.

## What changed from 57b

[Replaying both versions](inside-changes.json) reproduces every change on 1,373 of 4,763 existing pages. All compiler records agree. [Checking the SVG](../../tools/expression_lines.py) compares each centre line down to its bends, column, rows, position among the other elements and empty list of claims. Each identifier includes the style. The check reconstructs it from the attributes and validates truncation and the numbering of collisions. The other elements must be identical, including the text and code. Early trials of this check failed on a second copy of a repeated identifier and on a name longer than the identifier limit.

| Rendered pages | Changed pages | Changed strokes | Other changes |
|---|---:|---:|---:|
| [4,706 written](expression-lines.json) | 1,352 | 4,313 | 0 |
| [57 earlier controls](rare/expression-lines.json) | 21 | 44 | 0 |
| [24 paired inputs](pairs/expression-lines.json) | 7 | 32 | 0 |

Of [16,702 strokes](expression-states.json) on the written pages, 2,692 are dashed for an absent or possibly absent value, 927 show a partial move and 556 a mutable loan. Of the previously solid strokes, 138 now show a restriction to reads. [The stroke check](../../tools/expression_states.py) uses the input bits for the value and the restriction at that position. It caught 16,702 deliberately wrong strokes and 2,692 missing dashes. The same check passed on all [176 strokes of the 58 controls](rare/expression-states.json) including the added fixture, and all [113 in the pairs](pairs/expression-states.json).

[Rustc accepted five of eleven inserted uses](expression-controls.json). Reading `n` before `&mut n` works and reading it in the next operand fails. Reading the unmoved part works, reading the moved part or borrowing the whole fails. The argument to `v.push` may read `v` but a second mutable borrow fails. Using `self` after the transfer fails and assigning `b` after taking its reference fails. Each has an accepted control.

All 193 active plugin tests passed and three were ignored. The structural check on 4,544 programs found no error. [State and wording disagreements](probe-counts.json) are unchanged at 853 and 31. The [first reader](reader-delta.md) still reports 364 findings in 195 programs and the [second](reader2-delta.md) 551 in 291. The other reviews remain at 5,787 in 1,541 and [2,986 in 1,172](review9.json).

[Five of the original eight comparisons](format-pairs.json) agree directly, unchanged. The exchanged branches of p4_3 retain [the different brace drops](brace-drops.json). The duplicated caller result on p3_3 and a temporary for the guard on p3_5 remain open.

## Repeating the checks

Run these in a Steve allocation at the repository root with the pinned nightly. `BEFORE` and `AFTER` are the page archives for one set of inputs. `OUT` is a new output directory and `SCRATCH` a working directory. The commands for lines and states also take several groups of arguments.

```sh
python3 -IB core.artifacts/tools/expression_lines.py "$BEFORE" "$AFTER" "$OUT"
python3 -IB core.artifacts/tools/expression_states.py "$AFTER" "$OUT"
python3 -IB core.artifacts/tools/expression_controls.py "$OUT" "$SCRATCH"
```
