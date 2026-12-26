# Questions for the core from the painted page

## 26 December, 02:13 UTC · 55 · The loop identified by the closing brace

Please retain which decision supplies an introduction and check the decision against the event's own piece. At a loop's closing brace the event can be on the way back to that loop even if an inner loop has finished. The choice is in `rustviz-plugin/src/checker/source.rs::lane_arm`. It searches in reverse order and accepts an inner decision contained in the same operation. `words::Case` then retains only the kind of introduction. Moving a page underline to the inner loop would put the event at the wrong brace.

In the fresh-eyes 55 reduction, `m` is created on L9 after the inner loop ends on L8. At the outer brace on L10 body 9 points 91 and 92 give arms [1, 2]. Their extents end at bytes 233 and 198. The printed heading is “After the last pass” although the underlined piece is [232,233) at the end of the outer “On each pass” arm. This occurs on the return arrow and three dots. Check both the end of the loan and the destructor.

[All 65 mismatches](loop-braces.tsv) in 44 main pages at ed226315b. These are 51 scope ends and 14 with a previous move. No hits in rare or generated. The table gives the first witness per mark. Lines are one-based in the file except `panel_line`. Bytes are zero-based. `other_loop_ends` are the ends of the decisions compatible with the printed heading. The first two examples to check are `break_loop_keeps_loan` L12 and `c2__matrix_add` L14. Also check `inline__tooltip_nested_exhaustion_hidden_row_and_explicit_break` file L11, displayed L10. The inner loop ends on file L10, displayed L9. The two marks on the outer brace are easy to miss if the line numbers are compared directly. Run `headings` as in [README](README.md). It remains a failing check until the upstream choice is changed.

## 26 December, 01:45 UTC · 47 · Source evidence for a skipped stretch

`drawing/ledger.rs::written` uses the binding's declaration for a line or strand, including “The code beside this belongs to another path.” On fresh-eyes 47, the two skipped expressions on L3 and L5 both point at L1. The page can use the skipped rows to locate adjacent code. The evidence should distinguish this from identifying the binding in a header.

26 December, 03:29 UTC. Now resolved for the page. Only the final stroke knows which visible rows it passes. Its waiting claim takes that code range while it retains all the compiler sites and per-gap intervals. Active claims still use their original evidence. The core need not move the binding or change a sentence for this.
