# What the independent reader flagged

Checked 4706 pages (+ 3989 rustc probes, 11 skipped) in 66.55s -> 6151 findings

Each cell gives findings / programs. A reader flag needs checking. The first column is the supplied written33 run.

| Rule | written33 | written44b | Change |
|---|---:|---:|---:|
| total | 6310/2149 | 6151/2094 | -159 |
| story_move_line_out_of_panel | 9/4 | 0/0 | -9 |
| story_move_line_mismatch | 126/33 | 67/20 | -59 |
| story_until_past_or_oob | 6/2 | 0/0 | -6 |
| story_until_no_end | 253/78 | 2/2 | -251 |
| story_end_without_borrow | 0/0 | 0/0 | +0 |
| story_after_move_still_alive | 0/0 | 0/0 | +0 |
| story_reappear_without_gets | 4/4 | 4/4 | +0 |
| story_certainty_flip | 44/36 | 44/36 | +0 |
| story_drop_contradicts_state | 26/17 | 29/20 | +3 |
| story_after_scope_end | 10/4 | 10/4 | +0 |
| story_borrow_not_reflected | 66/57 | 26/20 | -40 |
| agree_call_missing_dot | 0/0 | 0/0 | +0 |
| agree_call_dot_mismatch | 0/0 | 0/0 | +0 |
| agree_fn_missing_arrow | 0/0 | 0/0 | +0 |
| agree_fn_arrow_mismatch | 0/0 | 0/0 | +0 |
| agree_arrow_dot_mismatch | 0/0 | 0/0 | +0 |
| agree_drop_triangle | 464/262 | 450/255 | -14 |
| agree_line_style | 813/203 | 813/203 | +0 |
| agree_header_copy_move | 0/0 | 0/0 | +0 |
| agree_header_mut | 2/1 | 2/1 | +0 |
| agree_bracket_ref | 0/0 | 0/0 | +0 |
| agree_column_subject | 6/3 | 190/127 | +184 |
| hover_unparsed_wording | 0/0 | 0/0 | +0 |
| hover_line_multi_state | 0/0 | 0/0 | +0 |
| hover_duplicate_sentence | 345/181 | 345/181 | +0 |
| hover_contradict_drop | 25/24 | 24/23 | -1 |
| hover_dangling_if_it_does | 111/83 | 115/86 | +4 |
| hover_self_transfer | 14/5 | 14/5 | +0 |
| hover_subject_mismatch | 0/0 | 0/0 | +0 |
| hover_kept_by_drop_wrong_line | 4/4 | 4/4 | +0 |
| source_phantom_column | 0/0 | 44/34 | +44 |
| source_compiler_method_name | 3967/1670 | 3967/1670 | +0 |
| source_drop_unmarked | 0/0 | 0/0 | +0 |
| source_return_unmarked | 0/0 | 0/0 | +0 |
| source_assign_no_gets | 0/0 | 0/0 | +0 |
| predict_rustc_disagree | 2/2 | 1/1 | -1 |
| predict_rustc_ref_not_mut | 13/13 | 0/0 | -13 |
