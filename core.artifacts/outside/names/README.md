# Type spellings outside the repository

**13,929 of 13,934 accepted programs drawn.** The four size refusals and one timeout repeated with the release binary. The timeout is `ui/drop/or-pattern-drop-order.rs`. The two former errors in `expressions_struct_expr_41.rs` and `into-boxed-slice.rs` both drew. Ten compiler crashes are outside the accepted count. 3,327 drawings have no caption, warning or note. They are still included.

## A regression during the change

The first attempted type parser failed on one of 4,486 programs, `learner/closures_returned_with_borrow.rs`. Rustc prints a reference to an opaque callable as `&impl for<'a> Fn(&'a u32) -> bool + '_`. A reference must group the bounds. Grouping it fixed that program. Requiring the complete diagnostic type to parse as Rust [still lost 73 programs](42b.md), all 73 again on repeat. These include local paths with anonymous segments, a type truncated with `...`, pattern types, const expressions and unsafe binders. [The individual messages](42b-failures.tsv.gz) are retained. Compiler diagnostics aren't a source language.

The [first run on 12 new fixtures](first-rare.json) also failed on two type names. I made a third error in the nested-array example myself. The integer in the boxed array inferred `i32` where I intended `u8`. The fixture now writes `5u8` and keeps the cast.

## Recovery

The checker now visits the type tree, including arguments that are themselves anonymous or extended types. Of [the 73 failures plus the two originals](42c.tsv.gz), 67 drew and eight failed on associated types. The eight [all drew after resolving the owner and the trait](42d.tsv.gz), including return types in traits. These two trials used debug builds.

[The full release run](42d.md) changed exactly the 73 omissions to success. Both runs used `scripts/no_crash/full.sh` and the same indexed 26,009 sources. The raw [before](42b-draw.tsv.gz) and [after](42d-draw.tsv.gz) tables each contain one extra trial, the script's serial retry of the timeout. The last row per file is the result. Separate repeats used `run.py --list` on every entry except successes and compiler rejections. [Before](42b-confirm.tsv.gz) all 88 classifications repeated. [After](42d-confirm.tsv.gz) all 15 repeated.
