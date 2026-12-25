# What the independent reader flagged

Checked 4706 pages in 387.31s (static 3.68s; types=52437, copy=17231, 1.3/1.4=2764, 5.x=6122, pred=40692/88200 [308 skipped]) -> 7590 findings

Each cell gives findings / programs. A reader flag needs checking. The first column is the supplied written37 run.

| Rule | written37 | written66n | Change |
|---|---:|---:|---:|
| total | 7116/2273 | 7590/2901 | +474 |
| story_move_line_out_of_panel | 9/4 | 0/0 | -9 |
| story_move_line_mismatch | 126/33 | 39/15 | -87 |
| story_until_past_or_oob | 6/2 | 0/0 | -6 |
| story_until_no_end | 268/81 | 3/3 | -265 |
| story_end_without_borrow | 0/0 | 0/0 | +0 |
| story_after_move_still_alive | 0/0 | 35/19 | +35 |
| story_reappear_without_gets | 4/4 | 71/48 | +67 |
| story_certainty_flip | 44/36 | 14/12 | -30 |
| story_drop_contradicts_state | 29/20 | 19/15 | -10 |
| story_after_scope_end | 10/4 | 127/66 | +117 |
| story_borrow_not_reflected | 0/0 | 0/0 | +0 |
| agree_call_missing_dot | 0/0 | 0/0 | +0 |
| agree_call_dot_mismatch | 0/0 | 288/220 | +288 |
| agree_fn_missing_arrow | 0/0 | 0/0 | +0 |
| agree_fn_arrow_mismatch | 0/0 | 4496/2226 | +4496 |
| agree_arrow_dot_mismatch | 0/0 | 0/0 | +0 |
| agree_drop_triangle | 450/255 | 0/0 | -450 |
| agree_line_style | 813/203 | 426/164 | -387 |
| agree_header_copy_move | 0/0 | 0/0 | +0 |
| agree_header_mut | 2/1 | 0/0 | -2 |
| agree_bracket_ref | 0/0 | 0/0 | +0 |
| agree_column_subject | 6/3 | 1673/879 | +1667 |
| hover_unparsed_wording | 0/0 | 0/0 | +0 |
| hover_line_multi_state | 0/0 | 0/0 | +0 |
| hover_duplicate_sentence | 345/181 | 45/33 | -300 |
| hover_contradict_drop | 24/23 | 17/14 | -7 |
| hover_dangling_if_it_does | 111/83 | 0/0 | -111 |
| hover_self_transfer | 14/5 | 0/0 | -14 |
| hover_subject_mismatch | 0/0 | 0/0 | +0 |
| hover_kept_by_drop_wrong_line | 4/4 | 0/0 | -4 |
| type_unreadable_name | 89/44 | 0/0 | -89 |
| source_phantom_column | 0/0 | 44/34 | +44 |
| source_compiler_method_name | 3967/1670 | 0/0 | -3967 |
| source_drop_unmarked | 0/0 | 0/0 | +0 |
| source_return_unmarked | 0/0 | 0/0 | +0 |
| source_assign_no_gets | 0/0 | 88/72 | +88 |
| source_missing_tail_return | 0/0 | 0/0 | +0 |
| source_missing_method_call | 0/0 | 5/4 | +5 |
| source_missing_fn_arg | 0/0 | 0/0 | +0 |
| source_missing_drop_mark | 0/0 | 0/0 | +0 |
| geom_segment_overlap | 0/0 | 0/0 | +0 |
| geom_timeline_gap | 0/0 | 100/73 | +100 |
| geom_arrow_reversed | 0/0 | 0/0 | +0 |
| type_rustc_mismatch | 6/3 | 75/56 | +69 |
| copy_rustc_mismatch | 0/0 | 0/0 | +0 |
| ref_target_rustc_mismatch | 6/3 | 8/6 | +2 |
| borrow_holder_rustc_mismatch | 7/4 | 16/11 | +9 |
| predict_rustc_disagree | 227/71 | 1/1 | -226 |
| predict_rustc_ref_not_mut | 549/371 | 0/0 | -549 |
