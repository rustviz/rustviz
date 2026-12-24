# What the independent reader flagged

Checked 4706 pages in 468.10s (static 4.10s; types=73387, copy=22913, 1.3/1.4=3398, 5.x=5964, pred=40178/259021 [822 skipped]) -> 6233 findings

Each cell gives findings / programs. A reader flag needs checking. The first column is the supplied written37 run.

| Rule | written37 | written43b | Change |
|---|---:|---:|---:|
| total | 7116/2273 | 6233/2092 | -883 |
| story_move_line_out_of_panel | 9/4 | 0/0 | -9 |
| story_move_line_mismatch | 126/33 | 67/20 | -59 |
| story_until_past_or_oob | 6/2 | 0/0 | -6 |
| story_until_no_end | 268/81 | 2/2 | -266 |
| story_end_without_borrow | 0/0 | 0/0 | +0 |
| story_after_move_still_alive | 0/0 | 0/0 | +0 |
| story_reappear_without_gets | 4/4 | 4/4 | +0 |
| story_certainty_flip | 44/36 | 44/36 | +0 |
| story_drop_contradicts_state | 29/20 | 29/20 | +0 |
| story_after_scope_end | 10/4 | 10/4 | +0 |
| story_borrow_not_reflected | 0/0 | 0/0 | +0 |
| agree_call_missing_dot | 0/0 | 0/0 | +0 |
| agree_call_dot_mismatch | 0/0 | 0/0 | +0 |
| agree_fn_missing_arrow | 0/0 | 0/0 | +0 |
| agree_fn_arrow_mismatch | 0/0 | 0/0 | +0 |
| agree_arrow_dot_mismatch | 0/0 | 0/0 | +0 |
| agree_drop_triangle | 450/255 | 450/255 | +0 |
| agree_line_style | 813/203 | 813/203 | +0 |
| agree_header_copy_move | 0/0 | 0/0 | +0 |
| agree_header_mut | 2/1 | 2/1 | +0 |
| agree_bracket_ref | 0/0 | 0/0 | +0 |
| agree_column_subject | 6/3 | 261/172 | +255 |
| hover_unparsed_wording | 0/0 | 0/0 | +0 |
| hover_line_multi_state | 0/0 | 0/0 | +0 |
| hover_duplicate_sentence | 345/181 | 345/181 | +0 |
| hover_contradict_drop | 24/23 | 24/23 | +0 |
| hover_dangling_if_it_does | 111/83 | 111/83 | +0 |
| hover_self_transfer | 14/5 | 14/5 | +0 |
| hover_subject_mismatch | 0/0 | 0/0 | +0 |
| hover_kept_by_drop_wrong_line | 4/4 | 4/4 | +0 |
| type_unreadable_name | 89/44 | 0/0 | -89 |
| source_phantom_column | 0/0 | 44/34 | +44 |
| source_compiler_method_name | 3967/1670 | 3967/1670 | +0 |
| source_drop_unmarked | 0/0 | 0/0 | +0 |
| source_return_unmarked | 0/0 | 0/0 | +0 |
| source_assign_no_gets | 0/0 | 0/0 | +0 |
| source_missing_tail_return | 0/0 | 0/0 | +0 |
| source_missing_method_call | 0/0 | 3/2 | +3 |
| source_missing_fn_arg | 0/0 | 0/0 | +0 |
| source_missing_drop_mark | 0/0 | 0/0 | +0 |
| geom_segment_overlap | 0/0 | 0/0 | +0 |
| geom_timeline_gap | 0/0 | 0/0 | +0 |
| geom_arrow_reversed | 0/0 | 0/0 | +0 |
| type_rustc_mismatch | 6/3 | 0/0 | -6 |
| copy_rustc_mismatch | 0/0 | 0/0 | +0 |
| ref_target_rustc_mismatch | 6/3 | 6/3 | +0 |
| borrow_holder_rustc_mismatch | 7/4 | 26/19 | +19 |
| predict_rustc_disagree | 227/71 | 7/5 | -220 |
| predict_rustc_ref_not_mut | 549/371 | 0/0 | -549 |
