# Questions for the core from the painted page

## 26 December, 09:02 UTC · 143 · A common end does not establish simultaneous lenders

On `field_two_lenders_arms_1354` L28 body 8, the first release on **t** is one item at 41 containing loans 1 and 5, issued at 16 and 30. The second at 42 contains 2 and 6 from 18 and 32. The arms issue 1 with 2 or 5 with 6. No traversal issues the loans named together. The same pair of names appears twice even though each loan ends only once. [lenders.rs](controls/lenders.rs) reproduces the two lists in body 3 L4 at 30 and 31 with borrowed arguments, and in body 5 L21 at 35 and 36 with owners. The parallel case on L10 has no such combination.

Please keep the alternative origins until the last decision to combine ends into one list. The locations and the pieces at which the loans end need no change in this example. [All sites and groups](lenders.tsv). Item numbers are in tooltip order starting at one. The last column is the sentence. `exclusive` gives pairs of loan numbers whose issue sites cannot reach each other in either direction. The two generated pages include `crash_hunt__src__ch_t19_or_pat_ref_mut_same_place` L22 and `stress__src__sf01_hrtb_fn_ptr` L26.

The comparison also includes the two lists after the last pass in `inline__iterator_holders_branch_loop_bypass_a_named_iterator` L4 and `p4_iterator_review` L61. In each, loans 0 and 3 are issued on different arms. A common time qualifier leaves the conjunction intact.

## 26 December, 08:29 UTC · 79 · Which loan reaches the new binding

See [delivery.rs](controls/delivery.rs) L2. In body 3 the lending arrow starts at 2 and reaches column 3, point 3. Its transfer is a reborrow of local 4 with two dereferences, named as what **y** points to. The receipt for the same **h** at 3 names loan 0, local 1 with no projection, **y** itself. The temporary loan of the slot and the final assignment are separate steps of the coercion. The former even permits **y** to be changed on L3 before the use of **h**. The actual loan table has only the temporary loan on this shared example.

On L19, body 7, the same mismatch is directly visible in the loan numbers. Loan 0 of local 1 goes into temporary 3 at bb0[2]. Loan 1 of **3 with two dereferences** goes to 2 at bb0[3]. The arrow reaching 2 names loan 1, the receipt takes 0. Compare the simple slot on L9 and the explicit reborrow on L14. Please carry the selected loan and target through the assignment explanation, including the temporary and the final adjusted place.

[All the differences](reborrow-receipts.tsv), including `borrow_into_element` L11, body 6 point 4, where the holder is a field. See [picture.md](picture.md), `delivery`. I also kept the separate coercion on L24 visible to this check. It has agreement on the mutable borrow even though the final binding is shared. Its two sentences alone cannot settle which mode to present.

## 26 December, 08:29 UTC · 134 · Loan ends omitted from the events

In [unused.rs](controls/unused.rs) L2, body 3 loan 0 begins at point 2. On the edge to point 3 the release says visible and unused_after, active during the assignment but inactive before and after. Both the named holder and the lending arrow exist. No End or Back for this loan reaches any dot or arrow. L3 introduces another exclusive borrower. Compare the plain initializer on L8 and the later use on L15. The first row is a particularly misleading case of two successive exclusive borrows. Please keep the explanation through selection of the named receipt and the first and last uses of a pattern binding.

[All instances](unused-ends.tsv), including main `rv3_issues__1649_or_pattern_ref_then_mut_use` L3, loan 2, points 7→8 and loan 0, points 4→5. In `rv3_issues__1640_for_collect_copied_head_borrow` L2, body 3 loan 0 begins at 15 and ends at 52→59. The temporary Vec regains its solid line at L6. Nothing names the end of **v**'s loan. The end mentioned at L3 is the inner reborrow. This may be a deliberate omission at the loop exit. Please decide separately. Details and counts in [picture.md](picture.md), check `releases`.

## 26 December, 08:25 UTC · 126 and 128 · Source pieces shared across alternatives

In [choices.rs](controls/choices.rs) body 3 L2 compare **t.1** giving to **x** or **y** at points 9 and 4, and **x** receiving from **t.1** or **t.2** at 9 and 6. Neither pair can coexist. The body 4 binding on L7 is the same shape at 7 and 4. Compare the actual sequence in body 5. The numbers separate occurrences in the code but both are spoken of as certain. On L17 body 6, both alternatives for the payload test at points 4 (bb2[0]) and 6 (bb5[0]) have the same single source piece and no visible number. The parent read can precede either. Please preserve the path condition when selecting the named actions and constructing their groups.

The `choices` check writes every such pair to `failures.jsonl` as mark, two zero-based item indices and both sets of compiler points. See [picture.md](picture.md) for counts including controls and how to interpret them. Examples for each group include

* Main `arm_binding_value_1327` L25 body 8, points 28 and 23. The receipt of **r3** comes from **x3** or directly from **t3**. In `destructuring_assign_branches_1253` L30 body 5 the move out of **s** is to **x** at 18 or to **y** at 31.
* Rare `guard_exit_selection` L36 body 6, points 52 and 64, Ok or Err. Rare `nested_guard_bindings` L8 body 3 has identical receipts at 32, 67, 100, 126 versus 152, 176, 200, 224.
* Generated `crash_hunt__src__ch_t19_or_pat_ref_mut_same_place` L22 body 34, points 33 and 42, mutable borrows from A or B. Generated `stress__src__sb292_either_res_if_let_guard_or_pat_guard_live_drop` L25 body 36 reads A or B at 65 and 67.

The absence of a path is conclusive for a pair of events. Whether a reader can infer the condition from the displayed code varies. Separate the items with an actual condition where possible.

## 26 December, 07:24 UTC · Drops across all incoming paths

* **130.** In [survivors.rs](controls/survivors.rs) L14, body 7, local 1 at point 30 (bb7[1]). Rustc shows the two guarded drops at blocks 12 and 11. On the normal arrivals from bb3 and bb6 the definite fields are respectively 1 and 0. The owner dot has Cleanup 2 and 3 with no triangle, and only the scope sentence. The sibling case on L24 taking the same field twice has a full triangle. The case on L33 permits an empty exit. Please keep the invariant across members before permitting independent ConditionalPart omissions. The reader needs both the grouped meaning and a way of identifying the applicable part.
* **131.** Same control L44 body 12, local 1 (p at point 29, bb6[3]). Field 2, a String, never moved. The elaborated whole-product drop is unguarded. Original and ladder both Always. The frequency is Sometimes. Both p and p.2 offer hollow signs. L49 body 13, local 1, point 13 at bb2[3] moves only the same non-dropping field. Original and ladder are still Always, frequency Never. No drop sign on either p or p.2. Please distinguish moves of non-dropping fields when projecting the cleanup to a product or carrying that cleanup to the field.

Other missing signs at normal exits where each path retains something follow. B and P identify witness body and point in the same drawings (ed226315b plus picture work).

* `d2_projected_drop_outcomes` L46, B16 P41, values. One array element remains whichever destructuring moved the other one.
* `inline__geometry_routes_array_fallback_has_one_dot_for_copy_and_move` L6, B3 P32, rows, and `slice_patterns_all_elems_1302` L47, B8 P104, am.
* `or_pattern_join_review` L39, B7 P97, temporary. One of the two pairs moved whole and the first String of the other pair also moved. Either way the other String remains.
* Generated `crash_hunt__src__ch_t22_or_pat_owned_diff_fields` L23, B34 P32, and the corresponding `t23_or_pat_owned_diff_fields_guard` L25, B34 P68, temporary.

Other hollow signs for unguarded cleanups of products (original and ladder Always) include the following.

* `manually_drop_maybe_moved_1147` L89, B20 P30 and L96, B21 P30. Moving the ManuallyDrop u.m or the plain v.n cannot affect the need to drop a.
* `known_bugs__1595_struct_arm_parts_moved` L264, B51 P21, de. The move of de.a is in an unreachable else.
* `or_pattern_let_different_fields_reassign` L8, B6 P101, p, and `or_pattern_let_reassign_holds` L10, B6 P113, p. Both reassign one member before the last drop.

## 26 December, 06:18 UTC · Which s the macro uses

* **120.** In [hygiene.rs](controls/hygiene.rs) at L5, body 3, the first s (local 1, column 1) moves at p10 bb2[2]. The second s (local 2, column 2) is borrowed at p6 bb1[4]. Their evidence at the page boundary has the **same** piece [203,210). Only the second s occurs there. The compiler has the two original spans, the single free name [153,154) in the definition and the substituted $x [141,143). On L14 in body 5 these roles reverse. At p6 the first s is borrowed at [376,377) and at p10 the second is moved via [387,389), while both pieces are [438,445). Please preserve the distinction between free and substituted names in the selected action pieces. Styling an s in `act!(s)` as the wrong binding would also misidentify the use that *is* there.

## 26 December, 06:03 UTC · Actions past the last state

* **115.** In [detached.rs](controls/detached.rs) L3–6, body 5, local 2 is assigned at point 5, copied at 17, and goes out of scope at 22. In `checks.picture` the entire list of states of n is `Before 9`. It runs down to L4, where a moves. There is no permission to paint leading into the L5 copy, though n is a Copy result independent of a. Check the holder invalidation in `checker/history.rs` and its precedence over demand in `checker/intervals.rs`.
* **45.** Same control, body 6, local 2 in column 6 is assigned at 3, copied at 8 and has its scope end at 35. The last state is `Before 6`. A last use for the borrow explains the end of its constraint on s. It doesn't explain the disappearance of the holder c above that separate scope end on L13.
* **15.** Same control L15–17, body 9, local 4 in column 12. The only state for r is `Before 6`. The borrow starts at 4, the use is at 66. At the latter point the timeline has a sign and a dot, with no incoming stroke since the await. Text's own line has `Before 65`. Please check which states survive suspension.
* **After suspension.** Two further pages have a visible use after a break in the input. In `stress__src__se05_drop_hold_across_await_multi`, body 38, local 5 (g, column 21) is assigned at 11 and moved at 103 on L25. Its line facts are Before 112, 118, 15. The last visible stroke before the move stops on L23. In `stress__src__se06_mut_ref_across_await_match_multi`, body 38, local 5 (r, column 21) has a single Before 9. The L25 and L26 borrows at 83 and 44 are respectively two and three displayed rows below the last stroke. These three don't have a misplaced incoming leg like `rv3_value_origins`. There is no binding interval to draw there.

## 26 December, 05:28 UTC · Which call returns, and to whom

* **117.** `unwind_paths_1884`, body 11, L41–42. On the reborrow of slot at point 3, the endpoint is Call(6), bb0[6]. Its only checked successor is cleanup bb1[0]. The written type returns !. Check `CallLimit::UntilReturn` against the presence of a normal edge, before promising “until it returns”.
* **118.** `inline__tooltip_assertion_path_postcondition_and_message_are_distinct` L4, body 3. The second item of the s dot uses point 31 (loan 5), call 39 and source [103,104). Its macro fork at 2 carries `failure_only`, with the token [65,72) naming the assertion itself. The internal formatting call may return. That particular assertion cannot both borrow s here and return. Preserve the difference between a method inside an argument and an endpoint ascribed to the outer invocation in the finished item.
* **50.** In [evidence.rs](controls/evidence.rs) L8 the two displayed “s borrows o mutably” items have the same [205,211) underline. In body 4 the loan starts at 1 before any arm is selected and the destination is at 14 on arm 1. The alternative reaches the end of the loan without s. Keep both the loan's and the receipt's conditions. The corresponding check of two transfers at L3 (48) already gives x the order 5,21 and y the order 3,27, with different first items, on this core.
* **57.** In the same control the name of local 1 is U+00E1 in body 5. Its token [394,397) on L18 is U+0061 followed by U+0301. The encoded names denote the same Rust binding. No column for it reaches the picture, including its L21 use. Only r gets a header. Check the comparison after removing `r#` in `checker/source.rs::written_identifier` and the corresponding independent comparison in the column test.
* **117 and 118 controls.** L27 and L31 have identical last words about a return. Body 8 goes only to cleanup bb7 from bb1[5]. Body 9 has a normal bb2 as well as cleanup bb9 from the corresponding terminator. In body 10 on L37 the formatting call inside the failure operand has a normal target too. There it is the choice of the macro as endpoint that needs checking.

## 26 December, 04:51 UTC · What cannot be repaired by moving the mark

I reproduced the following with [limits.rs](controls/limits.rs) on ed226315b and the exit drawing 3ffd6eeb1. The projection from facts to statements needs decisions upstream. Body numbers below are for that file.

* **106, L5–7.** Body 3, h receives s only at L5. The loan of b to s starts on L6. The line for b at point 13 names h and the return arrow at 16 comes from h. The ties witness at 13 connects loan 1 and local 4 via [3,9,4,8,6,7]. It explains a restriction but offers no path transferring the reference to h after L6. Please preserve the distinction between ties and holders through `checker/loans.rs::Relations` and `drawing/explain.rs::keepers`, including the origin of a release arrow.
* **107, L11–13.** Body 4, x has one unavailability explanation for two successive intervals. At 16 loan 0 is active. At 22 no loan is active. Both intervals exclude a read, only the earlier loan blocks an assignment. Please compare assigning and reading separately on each interval before `drawing/explain.rs::edge` decides on unavailability.
* **109, L17.** Body 5, the two underline ranges are [410,412) and [422,432). The s dot gives the same sentence about as_str twice. In the first `Passage::Lend` at 1 the subject is the holder as_str. In the second at 5 it is the method and the holder is q. The two numbers and their locations are right. Check the finished `By` subjects against call and place identities in the same body.
* **110, L27.** Body 11, the filled notch belongs on p. Its `DropSite` at bb2[8] includes the root and projections through field 1. Field 0 is the reference behind the surviving loan, used through r on L28. In `drawing/events.rs` the root drop can give the impression of permission to move the whole P into a call. Please keep that separate from cleanup of the String field when matching the scope end and its permissions.

## 26 December, 03:44 UTC · Further questions from the pictures

* **96.** In `inline__tooltip_pass_path_for_with_continue` L10, body 3 points 181 and 167 reach the closing brace through arms [1,3]. “On each pass” heads the drop. L6 moves the same String at 115 and L7 has scope ends 185 and 180 on jump 177 through [1,2]. The loop is the right one, so the brace test for 55 passes. To test what the heading asserts, compare the paths to *all* back edges with the paths covered by the event. In `checker/source.rs::lane_arm` the empty arm has no label. It still makes reaching the brace conditional.
* **73.** In `learner__moves_add_owned_text` the definitions of `add` have keys 18 on L5 and 19 on L12. Both pluses on L19, the one on L20 and the String addition on L13 all carry key 9. The viewer has no evidence to choose a definition. Please retain the statically selected implementation when `checker/tokens.rs` interns a function and through to the sign. A method spelling and the trait item alone lose that distinction. Generic and dynamic calls can lack one fixed implementation.
* **86.** An async closure such as `let c=async move || s;` can carry a value first to the closure, then into the returned coroutine. Both destinations can be “the closure” on one row. Please preserve the target environment between `checker/events.rs::environment` and `drawing/events.rs::destination`, and the association between forms of a result and their caller. A separate frame for each actual source closure will not by itself expose that second boundary.

## 26 December, 02:13 UTC · 55 · The loop identified by the closing brace

Please retain which decision supplies an introduction and check the decision against the event's own piece. At a loop's closing brace the event can be on the way back to that loop even if an inner loop has finished. The choice is in `rustviz-plugin/src/checker/source.rs::lane_arm`. It searches in reverse order and accepts an inner decision contained in the same operation. `words::Case` then retains only the kind of introduction. Moving a page underline to the inner loop would put the event at the wrong brace.

In the fresh-eyes 55 reduction, `m` is created on L9 after the inner loop ends on L8. At the outer brace on L10 body 9 points 91 and 92 give arms [1, 2]. Their extents end at bytes 233 and 198. The printed heading is “After the last pass” although the underlined piece is [232,233) at the end of the outer “On each pass” arm. This occurs on the return arrow and three dots. Check both the end of the loan and the destructor.

[All 65 mismatches](loop-braces.tsv) in 44 main pages at ed226315b. These are 51 scope ends and 14 with a previous move. No hits in rare or generated. The table gives the first witness per mark. Lines are one-based in the file except `panel_line`. Bytes are zero-based. `other_loop_ends` are the ends of the decisions compatible with the printed heading. The first two examples to check are `break_loop_keeps_loan` L12 and `c2__matrix_add` L14. Also check `inline__tooltip_nested_exhaustion_hidden_row_and_explicit_break` file L11, displayed L10. The inner loop ends on file L10, displayed L9. The two marks on the outer brace are easy to miss if the line numbers are compared directly. Run `headings` as in [README](README.md). It remains a failing check until the upstream choice is changed.

## 26 December, 01:45 UTC · 47 · Source evidence for a skipped stretch

`drawing/ledger.rs::written` uses the binding's declaration for a line or strand, including “The code beside this belongs to another path.” On fresh-eyes 47, the two skipped expressions on L3 and L5 both point at L1. The page can use the skipped rows to locate adjacent code. The evidence should distinguish this from identifying the binding in a header.

26 December, 03:29 UTC. Now resolved for the page. Only the final stroke knows which visible rows it passes. Its waiting claim takes that code range while it retains all the compiler sites and per-gap intervals. Active claims still use their original evidence. The core need not move the binding or change a sentence for this.
