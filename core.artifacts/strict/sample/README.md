# Forty cases from the 5,180

**21 misleading claims in this sample of 40 questions.** I found 15 faults on the page alone, 19 in the judgment alone and 6 on both sides. These are claims, and two came from the same file. A mark can make several claims. I graded the disputed one, reading the whole caption. I left all forty in the count.

The population is the 5,180 review records in the instruction proof for `bands2`, commit `f5ecb4e7`. [The script](../../tools/sample_forty.py) sorts the records and samples 40 without replacement with `random.Random(20261224)`. [The draw](sample.json) preserves the exact questions in draw order. The 40 controls compiled. Of the [70 inserted probes](probes.json) rustc accepted 29 and rejected 41. Each probe starts from the original program. Line numbers in the evidence are one-based. A probe goes before the indicated line or replaces a single expression at that line. Prefixes and replacements preserve line numbers.

A new use can prolong a borrow. I used the [compiler dump of each unchanged body](mir.json.gz) for actual loans, moves and drop glue. [The reasons on the marks](evidence.json) include the independent compiler events at their sites. No examples were run. Here “Page” includes wording or placement that would mislead a reader. “Both” includes a sound compiler fact described with the wrong source names and a judge that rejects that fact outright.

## Decisions

### 1. Judge · [`tuple_scrutinee_exit_drops` L26](../../../rustviz-plugin/tests/tuple_scrutinee_exit_drops.rs#L26)

> p moves to the temporary (Option&lt;String&gt;, Option&lt;String&gt;).

The judge reported “p goes into , into an operator, nowhere: it is only borrowed, not to the temporary (Option&lt;String&gt;, Option&lt;String&gt;)”.

The tuple is the match input. In bb0, p moves to _6 at instruction 3 and _6 into _5 at 6. Moving p before L27 gives E0382. The temporary has a real drop.

### 2. Both · [`learner/slices_command_patterns` L4](../../../rustviz-plugin/tests/learner/slices_command_patterns.rs#L4)

> old gets an immutable reference. ne reborrows what old points to immutably until it returns. old isn’t used after this, so the immutable borrow of old ends here.

The judge reported “old never has a borrow of old”.

The guard borrows local _33 into _34 at bb14[3]. Rustc accepts the use of old as &amp;&amp;str on L5. The compiler distinguishes the guard binding and the arm binding. The page uses the same name twice and the judge misses the real loan.

### 3. Both · [`or_pattern_ref_tuple_scrutinee` L7](../../../rustviz-plugin/tests/or_pattern_ref_tuple_scrutinee.rs#L7)

> field 0 of the temporary (Option&lt;String&gt;, Option&lt;String&gt;) owns an Option&lt;String&gt;.

The judge reported “field 0 of the temporary (Option&lt;String&gt;, Option&lt;String&gt;) has no value yet”.

This is an end dot. The tuple is initialized and both arms leave its fields in place. Its drop is at bb17[0], lowered to bb12. Saying the field still owns the value at this end misleads. Saying the field has no value yet is also wrong.

### 4. Page · [`edition2024/rv3_1969_00272` L28](../../../rustviz-plugin/tests/edition2024/rv3_1969_00272.rs#L28)

> What m points to is borrowed mutably by m2. You can’t use what m points to here.

The judge reported “no borrow of what m points to is in force here”.

Reading *m before L28 gives E0502. On the way into L29 it succeeds. The fork carries the incoming restriction into the true arm, where m2 has no further use.

### 5. Judge · [`assign_branch_struct_fields_1483` L27](../../../rustviz-plugin/tests/assign_branch_struct_fields_1483.rs#L27)

> b is borrowed immutably by h. Until L37, you can read b but not change or move it.

The judge reported “L27-28: this borrow of b ends on L24, not on L37”.

The first loan ends at the replacement of h. The next one holds the same restriction continuously on this arm. Moving b fails at L28, L31 and L37. Kind 5 gives the end of the restriction.

### 6. Judge · [`rv3_temporary_review` L21](../../../rustviz-plugin/tests/rv3_temporary_review.rs#L21)

> x isn’t used after this, so the mutable borrow of the temporary String ends here.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from x to the_temporary_String”.

The receiver is the temporary String from make(), with an extended lifetime. Loan 0 ends at the call in bb4[4]. The mark has both typed endpoints. The judge cannot match the printed temporary to its endpoint.

### 7. Judge · [`inline/drop_glyphs_two_fields_of_a_tuple_remain` L6](../../../rustviz-plugin/tests/inline/drop_glyphs_two_fields_of_a_tuple_remain.rs#L6)

> c moves to the temporary [String; 3].

The judge reported “c goes into array, nowhere: it is only borrowed, not to the temporary [String; 3]”.

The array owns the three Strings. c moves to _10 and then into array _7. Borrowing _7 for len comes later. Moving c before L7 gives E0382.

### 8. Page · [`assign_branch_struct_fields_1483` L96](../../../rustviz-plugin/tests/assign_branch_struct_fields_1483.rs#L96)

> The immutable borrow of b ends here.

The judge reported “behind L96 the borrow of b is still in force: k keeps it”.

The end at bb9[0] is for the old k, loan 0. On this arm loan 3 keeps b borrowed through L99. Moving b at L98 and L99 fails. The unqualified end on L96 suggests it is free.

### 9. Judge · [`ctor_literals_768` L29](../../../rustviz-plugin/tests/ctor_literals_768.rs#L29)

> s is borrowed immutably by b. Until L43, you can read s but not change or move it.

The judge reported “L29-30: this borrow of s ends on L41, not on L43”.

Loan 0 ends on L41 but another shared loan to d continues to L43. Moving s fails before L42 and L43 and succeeds at L44. The restriction printed on the line is right.

### 10. Page · [`inline/guard_rest_guard_rest_argument_leaves_from_the_guard` L7](../../../rustviz-plugin/tests/inline/guard_rest_guard_rest_argument_leaves_from_the_guard.rs#L7)

> n gets an i32. n is copied into the new i32. n goes out of scope.

The judge reported “n goes into an operator, into even: no value is built from it”.

The selected n is a Copy operand of division. Rustc accepts another copy before the division. The new i32 is the quotient. Saying n is copied into that new value implies a construction that does not occur.

### 11. Page · [`scrutinee_temp_split_1386` L54](../../../rustviz-plugin/tests/scrutinee_temp_split_1386.rs#L54)

> When let Ok(s) = make_res() is false, the temporary Result&lt;String, String&gt; goes out of scope; if it still has its value, that is dropped here.

The judge reported “the temporary Result&lt;String, String&gt; has its value on every way: it is always dropped”.

The false arm of let Ok(s) has an Err. The move from the Ok payload is in a different arm. On this arm rustc drops the intact Result in runtime bb13. The flag on the shared path does not make the drop optional here.

### 12. Judge · [`scope_drop_review` L69](../../../rustviz-plugin/tests/scope_drop_review.rs#L69)

> notify holds a function pointer.

The judge reported “L69-70: notify is a `fn()`, not a function pointer”.

The argument has type fn(). The assignment of notify to a fresh fn() at L70 checks. This is exactly a function pointer.

### 13. Page · [`edition2024/rv3_1969_00108` L18](../../../rustviz-plugin/tests/edition2024/rv3_1969_00108.rs#L18)

> When ? returns early, o goes out of scope; if it still has its value, that is dropped here.

The judge reported “o has its value on every way: it is always dropped”.

On this early return o is still the whole Option. Rustc accepts borrowing it on L18. Runtime bb59 conditionally drops its Some field. That condition concerns the existence of the field, not whether o has been moved.

### 14. Judge · [`learner/threads_scope_two_halves` L7](../../../rustviz-plugin/tests/learner/threads_scope_two_halves.rs#L7)

> thread::scope reborrows what right points to mutably until it returns.

The judge reported “the borrow of what right points to goes on behind L7”.

The call spans L7 through L14. The outer body's reborrow, loan 4, ends at the call in bb5[20]. A fresh use succeeds at L15. A statement on L8 is in the closure, before return.

### 15. Judge · [`or_pattern_if_let_tuple_scrutinee` L4](../../../rustviz-plugin/tests/or_pattern_if_let_tuple_scrutinee.rs#L4)

> b moves to the temporary (Option&lt;String&gt;, Option&lt;String&gt;).

The judge reported “b goes into , into an operator, nowhere: it is only borrowed, to x, not to the temporary (Option&lt;String&gt;, Option&lt;String&gt;)”.

b moves via _6 to tuple _4 before the pattern test. The later binding of x takes one selected payload. A second move of b in the arm gives E0382.

### 16. Judge · [`ext_temp_in_some_or_array_1357` L13](../../../rustviz-plugin/tests/ext_temp_in_some_or_array_1357.rs#L13)

> The temporary User gets a User.

The judge reported “it doesn't name the_temporary_User: nothing in it goes from make_user to the_temporary_User”.

Rustc writes make_user's result into _9 at bb2[7], borrows name, and drops _9 at bb11[2]. The test at L15 accepts u as Option&lt;&amp;String&gt;. The result arrow names both ends.

### 17. Page · [`alias_d_slot_capture` L16](../../../rustviz-plugin/tests/alias_d_slot_capture.rs#L16)

> second isn’t used on this branch, so the immutable borrow of b ends here.

The judge reported “second is used again on L17”.

Only failure of the assertion ends this loan here. There is no written branch for that failure. A fresh mutable borrow of second at L17 is accepted and that line uses second.

### 18. Page · [`alias_d_redirect` L14](../../../rustviz-plugin/tests/alias_d_redirect.rs#L14)

> The immutable borrow of b ends here. first isn’t used on this branch, so the immutable borrow of b ends here.

The judge reported “behind L14 the borrow of b is still in force: q, second keeps it; rustc: borrow later used by `&amp;q`”.

Two ends on the failure edge are reported as an unqualified end on L14. The written continuation still uses q and second on L15. It is wrong to present the failure as this continuation.

### 19. Both · [`rv3_issues/1804_or_pattern_irrefutable_first` L3](../../../rustviz-plugin/tests/rv3_issues/1804_or_pattern_irrefutable_first.rs#L3)

> t.1 may have no value yet.

The judge reported “on the ways a program can take t.1 has its value”.

The first pattern is irrefutable at run time. Rustc still rejects reading t.1 in the arm and after the match with E0382. The field was initialized, so the problem is a possible move. The judge ignores a borrow-checking path and the page says it might never have had a value.

### 20. Judge · [`learner/threads_scope_move_in_loop` L6](../../../rustviz-plugin/tests/learner/threads_scope_move_in_loop.rs#L6)

> thread::scope borrows greeting immutably until it returns.

The judge reported “the borrow of greeting goes on behind L6”.

The closure is part of the call from L6 to L12. Loan 1 in the caller ends at the call in bb8[10]. Rustc accepts moving greeting into cities immediately after the call. The next source line was inside the closure.

### 21. Page · [`edition2024/else_if_ended_borrow_join_1326` L55](../../../rustviz-plugin/tests/edition2024/else_if_ended_borrow_join_1326.rs#L55)

> e is borrowed mutably by r. You can’t use e here.

The judge reported “no borrow of e is in force here; rustc accepts `let _ = &amp;e;` behind L55”.

Reading e is refused before the fork and on the way to L58. The same read succeeds inside the true arm at L56. The restriction on the fork dot is ambiguous and false for that continuation.

### 22. Both · [`or_pattern_shadowed_name` L4](../../../rustviz-plugin/tests/or_pattern_shadowed_name.rs#L4)

> t.1 may have no value yet.

The judge reported “L4-5: on the ways a program can take t.1 has its value”.

The compiler rejects reading t.1 before L6 and inside the arm with E0382. The second alternative can move it for borrow checking. The page's no-value-yet explanation and the judge's definitely present explanation both fail.

### 23. Judge · [`extended_temp_block_branch_1383` L24](../../../rustviz-plugin/tests/extended_temp_block_branch_1383.rs#L24)

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from String::from to the_temporary_String”.

The String::from call puts its result in _3 at bb0[3]. Its drop is bb4[7]. Rustc accepts t as Option&lt;&amp;String&gt; at L25. The temporary receives the call result.

### 24. Judge · [`fx1_intu10_followups` L29](../../../rustviz-plugin/tests/fx1_intu10_followups.rs#L29)

> b goes out of scope. Its Box is dropped here.

The judge reported “a part of b moved out before: only the rest is dropped”.

Only field 0 moved. The field 1 read succeeds at L29 and field 0 gives E0382. There is a separate unconditional Box destructor call in runtime bb5. The caption names precisely the Box.

### 25. Page · [`rv3_v2_iterator_contents` L10](../../../rustviz-plugin/tests/rv3_v2_iterator_contents.rs#L10)

> iter isn’t used on this branch, so the immutable borrow of values ends here.

The judge reported “iter is used again on L24”.

The call on L24 uses iter. The invisible failure exit of the assertion on L10 is the only relevant split. That is no branch on which a reader can use the explanation.

### 26. Page · [`diverging_field_holder_1884` L32](../../../rustviz-plugin/tests/diverging_field_holder_1884.rs#L32)

> guard isn’t used after this, so the immutable borrow of text ends here.

The judge reported “no borrow of text ends on L32: it ends on L”.

The normal path diverges. On unwind, the guard has a real destructor reading the field, and the independent LoanEnd is at the cleanup bb2[0]. The page infers an unused holder from the absence of a normal successor.

### 27. Page · [`vfix14a2_nc5_break_if_value` L10](../../../rustviz-plugin/tests/vfix14a2_nc5_break_if_value.rs#L10)

> When d is true, n gets a D. When d is false, n gets a D.

The judge reported “n gets it on only some of the ways over L10”.

Both d alternatives stand inside the c arm. With c false neither runs. The dot gives a receipt for each d value with the outer condition absent on a single shared row.

### 28. Judge · [`box_partial_move_match_892` L37](../../../rustviz-plugin/tests/box_partial_move_match_892.rs#L37)

> bp goes out of scope. Its Box is dropped here.

The judge reported “a part of bp moved out before: only the rest is dropped”.

The moved field bp.a gives E0382 and bp.b can be read at L37. The separate call to the Box destructor is unconditional. The sentence names that destructor, not its payload.

### 29. Page · [`edition2024/fork_edge_places_1884` L53](../../../rustviz-plugin/tests/edition2024/fork_edge_places_1884.rs#L53)

> b may be borrowed immutably by r. You can read b here but not change or move it.

The judge reported “rustc rejects `let _ = &amp;mut b;` behind L53 only because b isn't mut, not for a borrow”.

The move of b fails at L53, succeeds at L54 and fails at L57. The fork says b cannot move here, though on the true continuation the previous borrow is already dead.

### 30. Judge · [`rv3_1957_shared_payload_swap` L85](../../../rustviz-plugin/tests/rv3_1957_shared_payload_swap.rs#L85)

> The value inside X is borrowed immutably by n. You can read the value inside X here but not change or move it.

The judge reported “no immutable borrow of the value inside X is in force on L85”.

The guard has two distinct incoming lanes. Loan 10 is shared on field 0 of X. Loan 4 covers Y on the other lane. Moving pattern just before L86 gives E0505 among the diagnostics. The judge misses the selected lane's loan.

### 31. Judge · [`edition2024/opaque_fork_end_1884` L12](../../../rustviz-plugin/tests/edition2024/opaque_fork_end_1884.rs#L12)

> route holds a function pointer.

The judge reported “L12-13: route is a `for&lt;&gt; fn((&amp;mut std::string::String, &amp;mut std::string::String)) -&gt; &amp;mut std::string::String`, not a function pointer”.

Route expands to a higher-ranked fn pointer. A fresh variable with precisely that expanded function pointer type accepts route at L13.

### 32. Both · [`inline/geometry_routes_guard_rail_renamed_first_binding_2` L3](../../../rustviz-plugin/tests/inline/geometry_routes_guard_rail_renamed_first_binding_2.rs#L3)

> x is an immutable reference to x.

The judge reported “L3-4: on a path here x borrows a, x, not x”.

The inner guard reference _4 borrows _3, while _3 refers to a. The judge treats the transitive target as an additional immediate target. A reader sees one x, and x is an immutable reference to x explains neither the binding nor the guard restriction. Rustc reports E0596 when x is reborrowed mutably.

### 33. Judge · [`inline/geometry_routes_terminal_path_staged_operand` L3](../../../rustviz-plugin/tests/inline/geometry_routes_terminal_path_staged_operand.rs#L3)

> l moves to the temporary String. When ? returns early, l goes out of scope; its value moved on L3, so nothing is dropped here.

The judge reported “l goes into , to pair.0, not to the temporary String”.

Before y? completes, l moves to _14 at bb8[3]. This String has its own drop in runtime bb9 if the operation exits early. On success pair.0 receives it. The judge follows only the latter route.

### 34. Judge · [`inline/box_tail_empty_box_on_the_last_arm` L18](../../../rustviz-plugin/tests/inline/box_tail_empty_box_on_the_last_arm.rs#L18)

> rest goes out of scope. Its Box is dropped here.

The judge reported “a part of rest moved out before: only the rest is dropped”.

Moving *rest leaves no payload to read at L18, as E0382 confirms. Drop elaboration nevertheless invokes the Box destructor in runtime bb8. The page describes that call.

### 35. Judge · [`branch_destructure_lenders_1405` L31](../../../rustviz-plugin/tests/branch_destructure_lenders_1405.rs#L31)

> The immutable borrow of w1 ends here. w1 goes out of scope. Its String is dropped here.

The judge reported “no borrow of w1 ends on L31: it ends on L30, L32, L33”.

On the let-else failure edge rustc permits moving w1 before the return on L31. The same move before L33 gives E0505. MIR uses the closing brace's span on the successor. The end belongs to the return arm.

### 36. Both · [`known_bugs/1653_or_pattern_unreachable` L31](../../../rustviz-plugin/tests/known_bugs/1653_or_pattern_unreachable.rs#L31)

> if_pair.1 may have no value yet.

The judge reported “L31-32: on the ways a program can take if_pair.1 has its value”.

Rustc reports E0382 for a read of if_pair.1 both inside the arm and afterwards. The value can have moved by the second pattern for static checking. It was initialized. Both the judge and the caption give the wrong explanation.

### 37. Page · [`inline/skipped_moves_return_leaves_above_both_moves` L3](../../../rustviz-plugin/tests/inline/skipped_moves_return_leaves_above_both_moves.rs#L3)

> When b is true, x moves to v.

The judge reported “x moves on only some of the ways over L3”.

Rustc assigns x to v on the path inside a and b. With a false, b is never evaluated and the function returns. The same-row arrow states only the inner condition.

### 38. Judge · [`inline/visible_receivers_written_method_spelling_survives_beside_the_macro` L5](../../../rustviz-plugin/tests/inline/visible_receivers_written_method_spelling_survives_beside_the_macro.rs#L5)

> actual isn’t used after this, so the immutable borrow of the temporary String ends here.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from actual to the_temporary_String”.

The formatted String lives beyond its creation. Loan 3 ends at bb10[4] and the typed return arrow goes from actual to the formatted temporary. The endpoint check misses the type name.

### 39. Page · [`inline/write_order_a_value_chosen_by_an_if_arrives_where_the_assignment_ends` L8](../../../rustviz-plugin/tests/inline/write_order_a_value_chosen_by_an_if_arrives_where_the_assignment_ends.rs#L8)

> h borrows a immutably. a stays borrowed until h is dropped on L10.

The judge reported “behind L10 the borrow is still in force: h keeps it”.

The replacement starts at L10. Moving a fails inside both arms at L11 and L13, then succeeds at L15. The old h is dropped once its replacement is ready. L10 makes that release look too early.

### 40. Page · `ref/read-programs/c2__iter_word_count` L14

> pairs holds a Vec that borrows text and what word points to.

The judge reported “L14-15: pairs borrows what word points to on no path here”.

The loop binding word is out of scope at L15, as E0425 confirms. The loan of text remains, as E0505 confirms. A relation derived through word survives as a second purported source of pairs.
