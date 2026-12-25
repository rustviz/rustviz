# What the independent reader flagged

Checked 4706 pages (+ 3988 rustc probes, 12 skipped) in 42.32s -> 7297 findings

Each cell gives findings / programs. A reader flag needs checking. The first column is the supplied written33 run.

| Rule | written33 | written66n | Change |
|---|---:|---:|---:|
| total | 6310/2149 | 7297/2838 | +987 |
| story_move_line_out_of_panel | 9/4 | 0/0 | -9 |
| story_move_line_mismatch | 126/33 | 39/15 | -87 |
| story_until_past_or_oob | 6/2 | 0/0 | -6 |
| story_until_no_end | 253/78 | 3/3 | -250 |
| story_end_without_borrow | 0/0 | 0/0 | +0 |
| story_after_move_still_alive | 0/0 | 35/19 | +35 |
| story_reappear_without_gets | 4/4 | 71/48 | +67 |
| story_certainty_flip | 44/36 | 14/12 | -30 |
| story_drop_contradicts_state | 26/17 | 19/15 | -7 |
| story_after_scope_end | 10/4 | 127/66 | +117 |
| story_borrow_not_reflected | 66/57 | 28/20 | -38 |
| agree_call_missing_dot | 0/0 | 0/0 | +0 |
| agree_call_dot_mismatch | 0/0 | 288/220 | +288 |
| agree_fn_missing_arrow | 0/0 | 0/0 | +0 |
| agree_fn_arrow_mismatch | 0/0 | 4496/2226 | +4496 |
| agree_arrow_dot_mismatch | 0/0 | 0/0 | +0 |
| agree_drop_triangle | 464/262 | 0/0 | -464 |
| agree_line_style | 813/203 | 426/164 | -387 |
| agree_header_copy_move | 0/0 | 0/0 | +0 |
| agree_header_mut | 2/1 | 0/0 | -2 |
| agree_bracket_ref | 0/0 | 0/0 | +0 |
| agree_column_subject | 6/3 | 1553/815 | +1547 |
| hover_unparsed_wording | 0/0 | 0/0 | +0 |
| hover_line_multi_state | 0/0 | 0/0 | +0 |
| hover_duplicate_sentence | 345/181 | 45/33 | -300 |
| hover_contradict_drop | 25/24 | 17/14 | -8 |
| hover_dangling_if_it_does | 111/83 | 0/0 | -111 |
| hover_self_transfer | 14/5 | 0/0 | -14 |
| hover_subject_mismatch | 0/0 | 0/0 | +0 |
| hover_kept_by_drop_wrong_line | 4/4 | 0/0 | -4 |
| source_phantom_column | 0/0 | 44/34 | +44 |
| source_compiler_method_name | 3967/1670 | 0/0 | -3967 |
| source_drop_unmarked | 0/0 | 0/0 | +0 |
| source_return_unmarked | 0/0 | 0/0 | +0 |
| source_assign_no_gets | 0/0 | 88/72 | +88 |
| predict_rustc_disagree | 2/2 | 4/4 | +2 |
| predict_rustc_ref_not_mut | 13/13 | 0/0 | -13 |
