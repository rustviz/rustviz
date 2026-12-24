# The hundred judgments on the written operations

**31 of the 100 disputed claims mislead on the page.** I found 24 faults on the page alone, 69 in the judgment alone and 7 on both sides. Applied to the 3,855 review records that is **1,195.05** estimated page faults. The agreed point estimate is below the 1,350 mark. This is an estimate for the disputed records only. It does not measure claims the judge missed.

The [questions](questions.md) were sent separately. The [draw](questions.json) used seed 20261225, committed before the switch. It includes 89 distinct programs. The unit is one disputed statement, so a mark may contain further text. I checked the disputed statement in the full caption and counted misleading timing or subject as a fault even where an underlying MIR operation exists. A correct claim can disagree with an inserted use on a different arm, body or side of the same operation.

All 100 controls compiled. Of 229 independent copies rustc accepted 117 and refused 112. [The edits](copies.json) are a prefix at a line or a substitution on a line. [The answers](probes.json) record later errors as well. Multiple errors can be due to the same inserted move. For example, removing a value can interfere with a later use while being legal at the insertion. An added use can extend a loan. The [unchanged MIR](mir.json.gz) and [marks and causes](evidence.json) establish the original dataflow and drops. No examples ran.

## By decision

| Decision | Page | Judge | Both | Total |
|---|---:|---:|---:|---:|
| Destination of an operand | 7 | 12 | 1 | 20 |
| Release of a loan | 7 | 11 | 0 | 18 |
| Passage endpoints | 0 | 11 | 0 | 11 |
| Destruction and remaining value | 1 | 9 | 0 | 10 |
| State at insertion on line | 0 | 3 | 5 | 8 |
| State when a parameter arrives | 0 | 7 | 0 | 7 |
| Target and holders of a loan | 3 | 4 | 0 | 7 |
| Placement of scope exit | 2 | 4 | 0 | 6 |
| Operand classified as read | 0 | 4 | 0 | 4 |
| Origin and destination of a borrow | 1 | 3 | 0 | 4 |
| Duration of a loan | 2 | 1 | 0 | 3 |
| Branch condition | 1 | 0 | 1 | 2 |

## Decisions

### 1. Judge · [closures_move_vec L4](../../../rustviz-plugin/tests/learner/closures_move_vec.rs#L4)

> banned owns a Vec.

The judge reported “rustc rejects `let _ = &banned;` behind L4 (E0382)”.

The dot is in the closure. Its environment owns banned. A reference to the Vec works in the closure on L4. E0382 on L5 concerns the outer binding that was moved into it.

L4 accepted · L5 E0382

### 2. Judge · [threads_arc_clone_loop L9](../../../rustviz-plugin/tests/learner/threads_arc_clone_loop.rs#L9)

> push borrows waiters mutably until it returns.

The judge reported “the borrow of waiters goes on behind L9”.

The push reservation is at bb19[5]. On normal return loan 3 ends on bb20[1] to bb21. A new mutable borrow of waiters immediately after the call succeeds on L12. L10 is inside a different body.

L12 accepted · L9 accepted

### 3. Judge · [p4_note_anchors L8](../../../rustviz-plugin/tests/p4_note_anchors.rs#L8)

> pair.0 is borrowed immutably by explicit and written.

The judge reported “L8-9: inferred keeps the borrow of pair.0 too, and isn't named; rustc: borrow later used by `&$left`”.

The compiler has two loans of pair.0 to explicit and written, and a distinct loan of the whole pair through which inferred is obtained. The adjacent pair line names inferred. A move of pair.0 conflicts too, but that does not give the field another direct loan.

L9 accepted · L9 E0505 · L10 E0505

### 4. Judge · [closures_compose L6](../../../rustviz-plugin/tests/learner/closures_compose.rs#L6)

> second owns a value.

The judge reported “second moved out”.

The move closure captures second. Its body borrows field 0 at bb0[1]. Borrowing it as B succeeds there and taking it from this Fn closure gives E0507. The outer move is how it arrived.

L6 accepted · L6 E0507

### 5. Judge · [p4_owner_segments_review L96](../../../rustviz-plugin/tests/p4_owner_segments_review.rs#L96)

> r isn’t used on this branch, so the immutable borrow of held ends here.

The judge reported “rustc's loan of held is mutable, not immutable”.

Loan 0 is shared. Mutating held gets E0502 on the r arm and works on L96. The edge to bb7 releases this loan before the new mutable borrow for push.

L94 E0502 · L96 accepted

### 6. Judge · [temporary_intervals_using_the_item_after_first_keeps_the_array_borrowe L3](../../../rustviz-plugin/tests/inline/temporary_intervals_using_the_item_after_first_keeps_the_array_borrowe.rs#L3)

> c moves to the temporary [String; 2].

The judge reported “c goes into array, nowhere: it is only borrowed, not to the temporary [String; 2]”.

The move of c at bb4[10] feeds the array _17. The array has a real drop at runtime bb5. Reading c afterwards gives E0382. The method borrows the array.

L3 E0382 · L4 E0382

### 7. Judge · [drop_order_retained_field_then_inner_then_outer L3](../../../rustviz-plugin/tests/inline/drop_order_retained_field_then_inner_then_outer.rs#L3)

> Its Box is dropped here.

The judge reported “a part of b moved out before: only the rest is dropped”.

After b.0 moves, the second component is still readable and borrowing the whole gives E0382. The remaining String drops separately. The two Box destructors still run in normal blocks 6 and 4.

L2 accepted · L2 E0382

### 8. Judge · [ref_end_on_other_path_1425 L14](../../../rustviz-plugin/tests/ref_end_on_other_path_1425.rs#L14)

> x1 isn’t used on this branch, so the immutable borrow of s1 ends here.

The judge reported “rustc's loan of s1 is mutable, not immutable”.

A fresh mutable borrow of s1 works on L14 and gets E0502 on L16. The old shared loan for x1 ends at entry to the first arm. The judgment looks at the new loan for m1.

L14 accepted · L16 E0502

### 9. Judge · [pattern_fixes_1169_1181_1177 L21](../../../rustviz-plugin/tests/pattern_fixes_1169_1181_1177.rs#L21)

> u moves to the temporary (String, String).

The judge reported “u goes into , nowhere: it is only borrowed, not to the temporary (String, String)”.

The tuple is built even though the second destination is a wildcard. Rustc reports E0382 on using u afterwards. The tuple _36 has a remaining field dropped at runtime bb11.

L21 E0382 · L22 E0382

### 10. Judge · [assign_branch_struct_fields_1483 L86](../../../rustviz-plugin/tests/assign_branch_struct_fields_1483.rs#L86)

> k borrows b immutably. b stays borrowed until k is dropped on L97.

The judge reported “on L97 this borrow is over already”.

The inserted move on L91 gets E0505 naming the borrow on L86 and the destructor of k. The old N is dropped at bb9[0] after evaluating the match that ends on L97. The E0505 on L98 instead names the separate loan on L94. Dropping the new k first permits moving b.

L91 E0505 · L98 E0505 · L98 accepted

### 11. Page · [p4_owner_segments_review L56](../../../rustviz-plugin/tests/p4_owner_segments_review.rs#L56)

> When inner is false, s moves into drop.

The judge reported “s moves on only some of the ways over L56”.

The false inner arm requires outer too. Reading s gives E0382 on L57 but works on L59 when outer is false, regardless of inner. The condition in front leaves that case out.

L57 E0382 · L59 accepted

### 12. Judge · [progen_1906_1127_44_event_on_dead_column L10](../../../rustviz-plugin/tests/edition2024/progen_1906_1127_44_event_on_dead_column.rs#L10)

> The immutable borrow of v ends here.

The judge reported “on a way over L10 to L12 rustc still has this loan of v”.

The mark stands in the [] arm. The release is on bb6 to bb12. A mutable borrow succeeds on L11. L12 starts a different pattern. L15 gets E0502 on yet another arm.

L11 accepted · L13 accepted · L15 E0502

### 13. Both · [shadow_identity_a_later_let_in_a_guard_shadows_the_previous_link_first L5](../../../rustviz-plugin/tests/inline/shadow_identity_a_later_let_in_a_guard_shadows_the_previous_link_first.rs#L5)

> The value inside Some moves to x.

The judge reported “the value inside Some goes to x, not to x”.

The move at bb8[5] is from a to _7, the first pattern x. The guard introduces a u8 x and then an i32 x. Rustc accepts i32 and rejects String for the x in drop on the displayed row. The bare name there misleads and the judge misses the genuine move to the earlier x.

L5 accepted · L5 E0308 · L5 E0382 · L4 accepted

### 14. Judge · [ref_static_lender_mut L9](../../../rustviz-plugin/tests/ref_static_lender_mut.rs#L9)

> This line reads what r points to.

The judge reported “what r points to is written on L9”.

The compound addition reads *r at bb0[8] and writes it at bb1[0]. The caption gives both actions. The expanded assignment also compiles.

L9 accepted · L9 accepted

### 15. Judge · [1626_repoint_return_let_else L8](../../../rustviz-plugin/tests/known_bugs/1626_repoint_return_let_else.rs#L8)

> The temporary Args goes out of scope.

The judge reported “the temporary Args's scope ends on L10, not on L8”.

The failed match takes runtime bb6 then bb7, dropping the Args before the assignment in the else on L8. The read of r in that arm compiles. L10 is the compiler span of the whole statement, not a statement reached later by this return.

L8 accepted · L11 accepted

### 16. Page · [brief_conditions_earlier_mutable_pattern_does_not_undo_the_later_moves L9](../../../rustviz-plugin/tests/inline/brief_conditions_earlier_mutable_pattern_does_not_undo_the_later_moves.rs#L9)

> If it still has its value, that is dropped here.

The judge reported “r has no value on any way: nothing is dropped”.

The Ok arm consumes r in unwrap while the Err arm moves its payload. Both inserted reads give E0382. The candidate drop in runtime bb8 lies behind an Ok test at bb9 and a flag cleared by moving the whole. No returning arm can drop r here.

L5 E0382 · L7 E0382

### 17. Page · [chain_assigns_ref_no_else_603 L10](../../../rustviz-plugin/tests/edition2024/chain_assigns_ref_no_else_603.rs#L10)

> The immutable borrow of t ends here.

The judge reported “on a way over L10 to L12 rustc still has this loan of t”.

The second test replaces r only after a successful pattern. Rustc accepts moving t just after that replacement, but a move after the whole if gets E0505. The arrow on the shared test row presents this as an unconditional end.

L10 E0505 · L10 accepted · L11 accepted · L13 E0505

### 18. Page · [temporary_let_chain_partly_moved L18](../../../rustviz-plugin/tests/edition2024/temporary_let_chain_partly_moved.rs#L18)

> if it still has its value, that is dropped here.

The judge reported “the temporary Result<String, String> has no value on any way: nothing is dropped”.

The caption is expressly about success. In that arm the Ok String was moved to u and the type probe confirms this is its new binding. Only a different variant has a remaining String. A possible drop of the successful Result here is misleading.

L16 accepted · L17 accepted · L16 accepted

### 19. Page · [shared_borrow_of_ref_var_925 L42](../../../rustviz-plugin/tests/shared_borrow_of_ref_var_925.rs#L42)

> s borrows gx immutably.

The judge reported “s gets no borrow of gx by its type”.

The borrow of gx itself goes into _4 at bb1[6] and ends just after bb1[7]. At that instruction s borrows through both dereferences of _4. Even with s used later, assigning or mutably borrowing the reference slot succeeds. The page promotes a transient borrow to a relation with s.

L42 accepted · L42 accepted · L43 accepted

### 20. Judge · [temporary_let_chain_scrutinee L19](../../../rustviz-plugin/tests/edition2024/temporary_let_chain_scrutinee.rs#L19)

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from label to the_temporary_String”.

Rustc accepts the String type for label(). Its result at bb12[7] is _14 with actual drops in runtime bb14 and bb24 on separate paths. The arrow names that result.

L19 accepted

### 21. Judge · [str8_loop_repoint_bottom_read_top L29](../../../rustviz-plugin/tests/shapes/str8_loop_repoint_bottom_read_top.rs#L29)

> After the last pass, w isn’t used after this, so the mutable borrow of b ends here.

The judge reported “no borrow of b is in force on L29: it ended before”.

The arrow expressly says after the last pass. Loan 6 ends on the exit edge bb8 to bb10. A second mutable borrow gives E0499 through L30, including the row the judge considers free. It succeeds on L31.

L25 E0499 · L29 E0499 · L30 E0499 · L31 accepted

### 22. Judge · [loop_break_call_arg L31](../../../rustviz-plugin/tests/loop_break_call_arg.rs#L31)

> When c is true, look reborrows what re points to immutably until it returns.

The judge reported “the borrow of what re points to goes on behind L31”.

When c is true the break supplies the reference used by look. The reborrow appears at bb5[0] and the loan on e ends on the normal call edge from bb7[2]. Rustc permits moving e on L33, immediately after the call.

L33 accepted · L31 accepted

### 23. Judge · [p4_indexed_review L105](../../../rustviz-plugin/tests/p4_indexed_review.rs#L105)

> shared borrows a immutably. a stays borrowed until shelf is dropped on L113.

The judge reported “shelf isn't used any more; shared keeps the borrow of a; rustc: borrow later used by `shared`”.

Rustc gives E0505 at L113 naming the borrow on L105 and the destructor of shelf. Shelf stores shared in its Watch as well as the vector. Explicitly disposing of shelf and then a before L112 compiles. Disposing of shelf after moving b would itself extend the use of b.

L113 E0505 · L113 E0505 · L112 accepted

### 24. Judge · [temporary_receipts_result_and_staging_on_one_row_have_one_producer L4](../../../rustviz-plugin/tests/inline/temporary_receipts_result_and_staging_on_one_row_have_one_producer.rs#L4)

> value moves to the temporary String.

The judge reported “value goes into consume, not to the temporary String”.

The first argument moves into _3 at bb1[3] before the second argument is evaluated. The latter cannot read value (E0382). On early return _3 needs the drop at runtime bb7. Passing it to consume is only one outcome.

L4 E0382 · L4 accepted

### 25. Judge · [box_partial_move_890 L40](../../../rustviz-plugin/tests/box_partial_move_890.rs#L40)

> Its Box is dropped here.

The judge reported “a part of bp moved out before: only the rest is dropped”.

On L27 bp.a is gone (E0382) and bp.b is readable. The remaining field has its own drop. The Box itself still has the deallocation call at runtime bb53.

L27 E0382 · L27 accepted

### 26. Judge · [methods_hit_current_player L13](../../../rustviz-plugin/tests/learner/methods_hit_current_player.rs#L13)

> n goes out of scope.

The judge reported “n's scope ends on L14, not on L13”.

The returning expression is the last operation of current. n is available for the index and then leaves at the exit. Inserting a statement after the expression on L14 fails to preserve the function result. There is no intervening statement where n should still be shown.

L13 accepted · L14 syntax, E0308

### 27. Judge · [reborrow_end_in_arm_then_fn_1532 L4](../../../rustviz-plugin/tests/reborrow_end_in_arm_then_fn_1532.rs#L4)

> When b is true, m2 isn’t used on this branch, so the mutable borrow of what m points to ends here.

The judge reported “no way with this condition comes here”.

L4 immediately before the closing brace belongs to the empty true arm. A new mutable borrow of *m works there. In the other arm the same probe gets E0499.

L4 accepted · L5 E0499

### 28. Judge · [ref_end_on_other_path_1425 L58](../../../rustviz-plugin/tests/ref_end_on_other_path_1425.rs#L58)

> x4 isn’t used on this branch, so the immutable borrow of s4 ends here.

The judge reported “on L58 the borrow of s4 is kept by m4, not by x4”.

The edge from bb1[10] ends the loan to x4. L58 then makes another shared loan for m4. Moving s4 on that arm causes later moved-value errors but no conflict with the old loan. In the other arm rustc also gives E0505 for x4.

L58 E0382 · L58 E0382 · L61 E0505, E0382

### 29. Judge · [1588_field_repoint_in_arm L51](../../../rustviz-plugin/tests/known_bugs/1588_field_repoint_in_arm.rs#L51)

> h isn’t used on this branch, so the immutable borrow of s ends here.

The judge reported “rustc has no loan of s on L51”.

The empty else starts without a further use of h. Rustc accepts moving s at L51. It rejects the move on L48 with E0505. The exit edge from bb0[11] to bb5 is precisely why the loan is gone in the else.

L51 accepted · L48 E0505

### 30. Judge · [struct_update_unbound L12](../../../rustviz-plugin/tests/struct_update_unbound.rs#L12)

> p.name moves to the temporary P.

The judge reported “p.name goes into , not to the temporary P”.

The struct update moves p.name and p.tag into _4 at bb4[3]. That P drops at runtime bb2. On L13 rustc rejects a use of p.name with E0382 and accepts p.n.

L12 E0382 · L13 E0382 · L13 accepted

### 31. Page · [borrow_end_nll L72](../../../rustviz-plugin/tests/borrow_end_nll.rs#L72)

> m1 isn’t used after this, so the mutable borrow of w ends here.

The judge reported “on L72 the borrow of w is kept by m2, not by m1”.

The tuple exchanges the references. Rustc still forbids a new mutable borrow of w before L72 with E0499 and identifies the use of m2 on that row. L73 works. The restriction ends there, but attributing its duration to m1 alone after its last use on L71 misleads.

L71 E0499 · L72 E0499 · L73 accepted

### 32. Judge · [try_in_tuple_scrutinee_arm L8](../../../rustviz-plugin/tests/try_in_tuple_scrutinee_arm.rs#L8)

> y moves to the temporary (Option<String>, Option<String>).

The judge reported “y goes into , nowhere: it is only borrowed, not to the temporary (Option<String>, Option<String>)”.

The match builds a tuple in _4. At bb0[4] y moves into the input for its second field. That field has a real drop. Even in the first arm a use of y gives E0382.

L8 E0382 · L10 E0382

### 33. Judge · [1699_try_projected_place L55](../../../rustviz-plugin/tests/known_bugs/1699_try_projected_place.rs#L55)

> Its Box is dropped here.

The judge reported “a part of maybe_nested moved out before: only the rest is dropped”.

The inner Result can have moved, as E0382 at L54 shows. Both allocations are still owned here on the ordinary exit. Runtime bb17 and bb16 contain the Box destructor calls.

L53 E0382 · L54 E0382

### 34. Judge · [threads_scope_finds_winner L7](../../../rustviz-plugin/tests/learner/threads_scope_finds_winner.rs#L7)

> thread::scope borrows tickets immutably until it returns.

The judge reported “the borrow of tickets goes on behind L7”.

The outer loan 0 ends at the thread::scope return from bb3[20] to bb4. A move into a fresh tickets on L17 is legal. Dropping it there breaks the later print, independently of the ended loan. L8 is inside the closure.

L17 E0382 · L8 accepted · L17 accepted

### 35. Judge · [1580_repoint_nested_arm_dead_loan L64](../../../rustviz-plugin/tests/known_bugs/1580_repoint_nested_arm_dead_loan.rs#L64)

> r isn’t used on this branch, so the immutable borrow of s ends here.

The judge reported “rustc has no loan of s on L64”.

The outer else ends the old loan on bb0[5] to bb9. Moving s in that arm succeeds on L64. On L58 the test of r gives E0505. Finding the loan absent inside the else agrees with this edge.

L58 E0505 · L64 accepted

### 36. Judge · [mut_ref_passed_as_shared_1329 L21](../../../rustviz-plugin/tests/mut_ref_passed_as_shared_1329.rs#L21)

> This line reads what r points to.

The judge reported “what r points to is written on L21”.

The read from *r at bb1[2] and write at bb2[0] are distinct. The page names both, as in the accepted expansion of the compound addition.

L21 accepted · L21 accepted

### 37. Judge · [break_field_out_1280 L97](../../../rustviz-plugin/tests/break_field_out_1280.rs#L97)

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from returned to the_temporary_String”.

The wildcard accepts a String annotation. The result _8 of returned at bb14[2] has its drop at runtime bb15. The judge misses the temporary named on the arrow.

L97 accepted

### 38. Judge · [struct_parts_follow_moves_1154_1168 L21](../../../rustviz-plugin/tests/struct_parts_follow_moves_1154_1168.rs#L21)

> q3 moves to the temporary (Q, i32).

The judge reported “q3 goes into , not to the temporary (Q, i32)”.

The wildcard does not stop construction of the tuple. The move from q3 at bb2[4] feeds _3 which drops at runtime bb1. Reading q3 afterwards gives E0382.

L21 E0382 · L22 E0382

### 39. Judge · [ext_temp_in_some_or_array_1357 L19](../../../rustviz-plugin/tests/ext_temp_in_some_or_array_1357.rs#L19)

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from String::from to the_temporary_String”.

The first array element has type &String. The result _4 from bb1[4] is the owned String it references, dropped at runtime bb5. The arrow gives the actual recipient.

L20 accepted · L19 accepted

### 40. Page · [ref_reassigned_other_ref_dead_1439 L67](../../../rustviz-plugin/tests/ref_reassigned_other_ref_dead_1439.rs#L67)

> The immutable borrow of s5 ends here.

The judge reported “behind L67 the borrow of s5 is still in force: x5 keeps it; rustc: borrow later used by `x5`”.

The loan going to r5 ends, but x5 has another loan. E0505 on L68 names its creation on L65 and use on L71. The unqualified caption sounds as if s5 is now free. L72 is the first successful move of those tested.

L67 E0505 · L68 E0505 · L72 accepted

### 41. Judge · [closures_compose L6](../../../rustviz-plugin/tests/learner/closures_compose.rs#L6)

> first owns a value.

The judge reported “first moved out”.

The closure owns the captured first. Field 1 is borrowed at bb0[5]. Taking first out of the Fn closure gives E0507, while borrowing it as A succeeds.

L6 accepted · L6 E0507

### 42. Judge · [assign_branch_reborrow_holder_1482 L59](../../../rustviz-plugin/tests/assign_branch_reborrow_holder_1482.rs#L59)

> w gets a Vec.

The judge reported “w gets no value on L59”.

The arm on L59 produces a Vec of mutable references, as the inserted type annotation confirms. This is the producer sign. The value goes through _12 at bb12[1] to w at bb18[0] or bb19[0] as the assignment finishes. A lookup for a direct store on the call row misses that transfer.

L59 accepted · L63 accepted · L59 accepted

### 43. Judge · [let_else_temp_fork_1481 L58](../../../rustviz-plugin/tests/let_else_temp_fork_1481.rs#L58)

> The temporary Option<(String, String)> goes out of scope.

The judge reported “the temporary Option<(String, String)>'s scope ends on L61, not on L58”.

The failed match on the return path drops the temporary at runtime bb4. b is absent on L58 (E0425). The successful path has b available on L60 and continues until L61. Its later end cannot be used for both paths.

L58 E0425 · L60 accepted

### 44. Judge · [scrutinee_temp_wording_794 L31](../../../rustviz-plugin/tests/scrutinee_temp_wording_794.rs#L31)

> f moves to x.

The judge reported “nothing is done with f on L31”.

The move starts with f going into Some on L30. The receiving pattern is on L31. The arm can read x as a String there and cannot read f (E0382). The arrow follows that value to x.

L30 E0382 · L31 accepted · L31 E0382

### 45. Judge · [cr_o18_loop_later L9](../../../rustviz-plugin/tests/shapes/cr_o18_loop_later.rs#L9)

> After the last pass, r isn’t used after this, so the immutable borrow of b ends here.

The judge reported “no borrow of b is in force on L9: it ended before”.

The disputed sentence explicitly concerns the loop exit. The inserted move on L10 reports E0505 with a later use on L8 of another pass. The release on bb8 to bb10 corresponds to the successful move after the loop on L11.

L8 E0505, E0382 · L10 E0382, E0505 · L11 accepted

### 46. Judge · [exit_maybe_init_1436 L108](../../../rustviz-plugin/tests/exit_maybe_init_1436.rs#L108)

> When c is true, the temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from String::from to the_temporary_String”.

Only the true arm constructs this String, as the condition states. The branch results give an &String. The temporary _5 has drop blocks 23 and 24. The judge does not recognize its name.

L109 accepted · L108 accepted

### 47. Judge · [box_partial_move_890 L40](../../../rustviz-plugin/tests/box_partial_move_890.rs#L40)

> Its Box is dropped here.

The judge reported “a part of bq moved out before: only the rest is dropped”.

A read of bq.s fails with E0382 while bq.k is readable. The call disposing of the Box allocation remains in runtime bb36. The caption makes no claim that s is still in the box.

L31 E0382 · L31 accepted

### 48. Judge · [geometry_routes_guard_rail_borrowed_match L6](../../../rustviz-plugin/tests/inline/geometry_routes_guard_rail_borrowed_match.rs#L6)

> item goes out of scope.

The judge reported “item's scope ends on L12, not on L6”.

This continue exits the current iteration at L6. The relevant drop is at runtime bb18. A read immediately before continue is legal. The other arm with the use on L12 is a different way through the loop.

L6 accepted · L12 accepted

### 49. Judge · [rv3_temporary_review L58](../../../rustviz-plugin/tests/rv3_temporary_review.rs#L58)

> The caller passes a function pointer as f.

The judge reported “f is a `fn() -> !`, not a function pointer”.

A binding of type fn() -> ! accepts f. Divergence concerns the result of calling this function pointer.

L59 accepted

### 50. Judge · [assign_branch_struct_fields_1483 L25](../../../rustviz-plugin/tests/assign_branch_struct_fields_1483.rs#L25)

> r borrows a immutably. a stays borrowed until h is dropped on L37.

The judge reported “on a path here a's borrow is held by r, not by h; rustc: borrow later used by `r`”.

On this arm r goes into H on L26. E0505 at L37 names the later destructor. Dropping h first permits the move of a. The caption already names r at creation and h at the end.

L37 E0505 · L37 accepted

### 51. Judge · [manually_drop_maybe_moved_1147 L89](../../../rustviz-plugin/tests/manually_drop_maybe_moved_1147.rs#L89)

> Its S is dropped here.

The judge reported “a part of u moved out before: only the rest is dropped”.

Reading all of u or its m can fail with E0382 but u.a is always present. Moving a ManuallyDrop field removes no drop obligation. Rustc emits unconditional drop glue for u of type S at runtime bb7[1], exactly the subject of this caption.

L89 E0382 · L89 accepted · L89 E0382

### 52. Page · [tooltip_receiver_interval_split_question L3](../../../rustviz-plugin/tests/inline/tooltip_receiver_interval_split_question.rs#L3)

> val isn’t used after this, so the mutable borrow of o ends here.

The judge reported “the program has no variable `val`: the compiler made it”.

The loan ends at the call, but val is compiler storage in the expansion of ?. An inserted read gets E0425. The user can borrow o again on L4. There is no source binding val to explain the release.

L4 E0425 · L4 accepted

### 53. Judge · [opaque_fork_end_1884 L7](../../../rustviz-plugin/tests/edition2024/opaque_fork_end_1884.rs#L7)

> The caller passes a function pointer as route.

The judge reported “route is a `for<> fn((&mut std::string::String, &mut std::string::String)) -> &mut std::string::String`, not a function pointer”.

Rustc accepts route as the higher-ranked function pointer taking a pair of mutable references and returning one. The lifetime binder does not change this type category.

L8 accepted

### 54. Both · [or_pattern_while_let_different_places L3](../../../rustviz-plugin/tests/or_pattern_while_let_different_places.rs#L3)

> u.1 may have no value yet.

The judge reported “L3-4: on the ways a program can take u.1 has its value”.

Both elements started initialized. Rustc gives E0382 for u.1 in the body and also for u.0. The checker allows for the second alternative moving u.1. Neither the initial absence suggested by the page nor the assurance of a value from the judgment describes this.

L4 E0382 · L4 E0382

### 55. Page · [refcell_match_on_borrow L5](../../../rustviz-plugin/tests/learner/refcell_match_on_borrow.rs#L5)

> borrow borrows queue immutably. queue stays borrowed until n is dropped on L8.

The judge reported “n has no borrow of queue on L5”.

The arm binding n is an &i32 with no destructor. It does not even exist on the None arm. Rustc drops the temporary Ref at runtime bb16. Moving queue at L9 works.

L6 accepted · L7 E0425 · L9 accepted

### 56. Judge · [closures_compose L6](../../../rustviz-plugin/tests/learner/closures_compose.rs#L6)

> second moves into the closure.

The judge reported “it doesn't name caller: nothing in it goes from second to caller”.

The move of second at bb0[0] builds the closure directly in return place _0. A subsequent use of second in the enclosing function gives E0382. The value sent to the caller is the closure that the arrow names.

L6 E0382 · L6 accepted

### 57. Judge · [rv3_temporary_review L21](../../../rustviz-plugin/tests/rv3_temporary_review.rs#L21)

> x isn’t used after this, so the mutable borrow of the temporary String ends here.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from x to the_temporary_String”.

x can be used as a mutable reference to String. The original loan of _2 ends on bb4[4] to bb5 and the temporary drops in bb5. An added use on L22 would extend the lifetime. The original return arrow names the right loan and temporary.

L21 accepted · L22 accepted

### 58. Judge · [let_temp_dropped_at_panic L7](../../../rustviz-plugin/tests/let_temp_dropped_at_panic.rs#L7)

> When x == 0 is true, r isn’t used on this branch, so the immutable borrow of the temporary String ends here.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from r to the_temporary_String”.

The true edge bb1[6] to bb2 ends the borrow behind r before panic. The other arm uses r. An extra use in the panic arm compiles and would extend that loan. The original arrow names its actual String temporary.

L7 accepted · L8 accepted

### 59. Judge · [1711_struct_array_elem_and_box_content_moved L7](../../../rustviz-plugin/tests/rv3_issues/1711_struct_array_elem_and_box_content_moved.rs#L7)

> Its Box is dropped here.

The judge reported “a part of p.q moved out before: only the rest is dropped”.

The contents of p.q have moved (E0382). p.z remains readable. The separate Box destructor for p.q is in runtime bb9.

L6 accepted · L6 E0382

### 60. Judge · [scrutinee_literal_temps_954 L33](../../../rustviz-plugin/tests/scrutinee_literal_temps_954.rs#L33)

> field name of the temporary Q moves to the temporary (Option<String>, String).

The judge reported “field name of the temporary Q goes into , nowhere: it is only borrowed, not to the temporary (Option<String>, String)”.

The move from _54.0 at bb39[0] feeds the match tuple _51. Both it and the remaining part of Q have drops. Naming the Q shows that taking its String leaves tag readable and a second use of name gives E0382.

L33 accepted · L33 E0382

### 61. Both · [or_pattern_tuple_scrutinee_nested L30](../../../rustviz-plugin/tests/or_pattern_tuple_scrutinee_nested.rs#L30)

> field 1 of field 1 of the temporary (String, (String, String)) may have no value yet.

The judge reported “L30-31: on the ways a program can take field 1 of field 1 of the temporary (String, (String, String)) has its value”.

Both parts of w were initialized. Naming the scrutinee tuple and reading its last field gives E0382 because the second alternative may move it. The page suggests missing initialization. The judge treats that alternative as absent.

L29 E0382 · L31 E0382

### 62. Both · [opposed_choices_an_untaken_move_and_its_receipt_still_describe_their_o L3](../../../rustviz-plugin/tests/inline/opposed_choices_an_untaken_move_and_its_receipt_still_describe_their_o.rs#L3)

> When b is true, x moves into the new Option.

The judge reported “nothing is done with x on L3; it is true the other way round”.

The move is compiled at bb2[0]. Rustc reports E0382 on the read after it even though the outer test is !b. The judge denies that move. The page mentions only b being true, omitting the opposing outer requirement on the same row.

L4 accepted · L3 E0382 · L3 accepted

### 63. Judge · [opt_middle_name L26](../../../rustviz-plugin/tests/inline/opt_middle_name.rs#L26)

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from full_name to the_temporary_String”.

Rustc accepts String for the result of full_name. The call at bb5[10] stores it in _10, dropped in runtime bb6. The arrow identifies this temporary.

L26 accepted

### 64. Page · [leaving_arms_value_skips_a_match_arm_that_returns L9](../../../rustviz-plugin/tests/inline/leaving_arms_value_skips_a_match_arm_that_returns.rs#L9)

> engine gets a String.

The judge reported “engine gets no value on L9”.

The assignment is inside the first arm on L4. Rustc accepts a read there immediately afterwards. The other arm still gives E0381 before returning. L9 merely closes the match. Putting the acquisition there hides where engine was assigned.

L4 accepted · L6 E0381 · L10 accepted

### 65. Judge · [drop_glyphs_two_fields_of_a_tuple_remain L6](../../../rustviz-plugin/tests/inline/drop_glyphs_two_fields_of_a_tuple_remain.rs#L6)

> b moves to the temporary [String; 3].

The judge reported “b goes into array, nowhere: it is only borrowed, not to the temporary [String; 3]”.

The move of b at bb3[8] feeds the array _7. Its drop is at runtime bb4. Using b on the following line gives E0382.

L6 E0382 · L7 E0382

### 66. Page · [1694_nested_overlapping_loans L20](../../../rustviz-plugin/tests/known_bugs/1694_nested_overlapping_loans.rs#L20)

> The immutable borrow of v17 ends here.

The judge reported “behind L20 the borrow of v17 is still in force: other17 keeps it; rustc: borrow later used by `other17`”.

The end is for the first() loan on one edge. The loan through other17 survives. Rustc rejects moving v17 on L21 and L26 and permits it on L27. The unqualified end at the test suggests the restriction has been lifted.

L21 E0505 · L26 E0505 · L27 accepted

### 67. Judge · c1__iter_zip_scores L11 (reader program)

> This line reads bonus.

The judge reported “bonus is lent mutably on L11”.

The capture gives the closure a mutable reference. Inside it bonus is read at bb0[4] and written at bb1[0]. The page shows both and the equivalent explicit assignment compiles.

L11 accepted · L11 accepted

### 68. Page · e3__labels_break_value L24 (reader program)

> product goes out of scope.

The judge reported “product's scope ends on L25, not on L24”.

A read of product is still accepted before the closing brace on L25, after the match ends. L26 gets E0425. The scope mark on L24 is one row too early.

L25 accepted · L26 E0425

### 69. Page · [literal_holds_refs_1433 L23](../../../rustviz-plugin/tests/literal_holds_refs_1433.rs#L23)

> The loop borrows e immutably. e stays borrowed until x is dropped on L23.

The judge reported “behind L23 the borrow is still in force: a hidden value, x keeps it”.

x is _123 of type &String with no drop. Rustc rejects moving e in the body and permits it after the loop. The destructor is for the iterator _116 at runtime bb48. The caption gives that destructor to x and puts it on L23.

L24 E0505, E0382 · L26 accepted · L24 accepted

### 70. Page · [vfix14a2_nc5_break_if_value L10](../../../rustviz-plugin/tests/vfix14a2_nc5_break_if_value.rs#L10)

> When d is true, a moves to n.

The judge reported “a moves on only some of the ways over L10”.

Breaking with a requires c and d. The probe after moving a in the break gives E0382. When c is false a is still available on this pass whatever d is.

L10 E0382 · L10 accepted

### 71. Judge · [non_ascii_names_1160 L12](../../../rustviz-plugin/tests/non_ascii_names_1160.rs#L12)

> 名前 gets a String.

The judge reported “it doesn't name 名前: nothing in it goes from String::from to 名前”.

The result goes to _21 at bb6[3]. Rustc accepts a reference to 名前 as &String. Moving it before taking r gives E0382. The endpoint and the Japanese name agree.

L13 accepted · L12 E0382

### 72. Both · [rv3_1907_1127_05_line_through_fork L8](../../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_05_line_through_fork.rs#L8)

> s3 holds a unit value.

The judge reported “L8-9: s3 is a `()`, not a unit value”.

Inside the labelled block a read of s3 on L9 gives E0425. It is still being initialized. L10 accepts it as (). The unit type is correct, so the judge objects to the wrong thing.

L9 E0425 · L10 accepted

### 73. Judge · [let_pattern_literal_unbound_moves L22](../../../rustviz-plugin/tests/let_pattern_literal_unbound_moves.rs#L22)

> u moves to the temporary [String; 3].

The judge reported “u goes into array, nowhere: it is only borrowed, not to the temporary [String; 3]”.

The array owns u before the pattern borrows its first element. Rustc rejects access to u on L23 with E0382. The array _36 drops at runtime bb25.

L22 E0382 · L23 E0382

### 74. Judge · [slices_double_ends L6](../../../rustviz-plugin/tests/learner/slices_double_ends.rs#L6)

> This line reads what only points to.

The judge reported “what only points to is written on L6”.

The multiplication reads the element through only at bb7[2], then stores into it at bb8[0]. Both operations are named and the explicit assignment compiles.

L6 accepted · L6 accepted

### 75. Judge · [p4_owner_segments_review L72](../../../rustviz-plugin/tests/p4_owner_segments_review.rs#L72)

> l isn’t used on this branch, so the mutable borrow of left ends here.

The judge reported “no borrow of left is in force on L72: it ended before”.

The edge from bb0[8] to bb3 releases the loan at the start of the else. A fresh mutable borrow of left succeeds at L72, and gets E0499 on the other arm before l is used.

L71 E0499 · L72 accepted

### 76. Judge · [1796_dead_loan_maybe_repoint L6](../../../rustviz-plugin/tests/known_bugs/1796_dead_loan_maybe_repoint.rs#L6)

> The immutable borrow of x ends here.

The judge reported “rustc's loan of x is mutable, not immutable”.

The old loan to r is shared. It ends before push on this arm. A mutable borrow of x works on L6 and fails with E0502 before the use of r on L12. The judgment confuses the new mutable loan with the old one.

L6 accepted · L12 E0502

### 77. Judge · [1809_nested_box_move_out L5](../../../rustviz-plugin/tests/rv3_issues/1809_nested_box_move_out.rs#L5)

> Its Box is dropped here.

The judge reported “a part of boxed moved out before: only the rest is dropped”.

The String moves to text, and reading boxed gets E0382. Both Box allocations still require cleanup. The destructor calls are in runtime bb4 and bb8.

L4 E0382 · L4 accepted

### 78. Page · [one_line_diamond_1306_1308_1309 L48](../../../rustviz-plugin/tests/one_line_diamond_1306_1308_1309.rs#L48)

> When d is false, e gets a String

The judge reported “e gets it on only some of the ways over L48”.

The last arm runs only when c and d are both false. Reading h works after a = f and gives E0382 after e = h. The condition d alone cannot identify that replacement.

L48 accepted · L48 E0382

### 79. Judge · [opaque_fork_end_1884 L16](../../../rustviz-plugin/tests/edition2024/opaque_fork_end_1884.rs#L16)

> route holds a function pointer.

The judge reported “L16-17: route is a `for<> fn((&mut std::string::String, &mut std::string::String)) -> &mut std::string::String`, not a function pointer”.

Rustc accepts the explicit higher-ranked function pointer annotation for route before L17. The use on L13 did not consume this Copy value.

L17 accepted

### 80. Page · [ref_last_line L3](../../../rustviz-plugin/tests/inline/ref_last_line.rs#L3)

> last holds an Option that borrows what text points to and what line points to.

The judge reported “L3-4: last borrows what line points to on no path here”.

Before L4 last can still be None or contain a slice from an earlier pass. The new line has only just been bound. The assignment using its trimmed slice comes on L8. The caption gives the current binding as a source of the old value.

L4 accepted · L3 accepted · L10 E0423 · L4 accepted

### 81. Both · [or_pattern_let_struct_different_places L5](../../../rustviz-plugin/tests/or_pattern_let_struct_different_places.rs#L5)

> t.1 may have no value yet.

The judge reported “L5-6: on the ways a program can take t.1 has its value”.

t.1 had a P from initialization. The alternative that moves it to x is counted by borrow checking. Reads of t.1 and t.0 both get E0382. The page gives an initialization explanation and the judge disregards the possible move.

L6 E0382 · L6 E0382

### 82. Judge · [closures_counter_returned_twice L3](../../../rustviz-plugin/tests/learner/closures_counter_returned_twice.rs#L3)

> count is copied into the closure.

The judge reported “it doesn't name caller: nothing in it goes from count to caller”.

The capture copies count into the closure in _0 at bb0[3]. Rustc accepts it as u32. The caller receives exactly the closure named by the caption.

L4 accepted · L3 accepted

### 83. Judge · [1787_box_emptied_return_if L8](../../../rustviz-plugin/tests/rv3_issues/1787_box_emptied_return_if.rs#L8)

> Its Box is dropped here.

The judge reported “a part of b moved out before: only the rest is dropped”.

Reaching L8 skips the early return. The original contents have already moved, so reading them fails with E0382. Replacing b is allowed. Without replacement the Box destructor is at runtime bb11.

L7 E0382 · L7 accepted

### 84. Judge · [dead_else_review_1873 L94](../../../rustviz-plugin/tests/edition2024/dead_else_review_1873.rs#L94)

> saved may have no value yet.

The judge reported “L94-95: on the ways a program can take saved has its value”.

Reading saved or passing it to drop after the conditional gives E0381. Rustc explicitly describes the binding as possibly uninitialized, even with this irrefutable source pattern.

L95 E0381 · L94 E0381

### 85. Page · [ref_end_on_other_path_1425 L70](../../../rustviz-plugin/tests/ref_end_on_other_path_1425.rs#L70)

> x5 isn’t used after this, so the immutable borrow of s5 ends here.

The judge reported “on a way over L70 to L74 rustc still has this loan of s5”.

This arrow on the pattern row omits the successful-match condition. A mutable borrow works on L71, but the same use on L74 gets E0502 because x5 is still needed on that path. The unqualified end on L70 is misleading.

L71 accepted · L74 E0502

### 86. Judge · [ctor_literals_768 L29](../../../rustviz-plugin/tests/ctor_literals_768.rs#L29)

> Until L43, you can read s but not change or move it.

The judge reported “L29-30: this borrow of s ends on L41, not on L43”.

The loan kept by b ends on L41 but the restriction on s continues through d. Moving s before L42 or L43 gives E0505. Before L44 the move succeeds. The claim gives the duration of the restriction.

L42 E0505 · L43 E0505 · L44 accepted

### 87. Judge · [geometry_routes_match_position_jump_around_loop L13](../../../rustviz-plugin/tests/inline/geometry_routes_match_position_jump_around_loop.rs#L13)

> Its Box is dropped here.

The judge reported “a part of node moved out before: only the rest is dropped”.

On this break node.val moves out. The probes allow a read of node.next and reject borrowing all of node. The remaining field and the Box have separate cleanup, including the normal Box call in bb12.

L13 accepted · L13 E0382

### 88. Page · [p4_owner_segments_review L56](../../../rustviz-plugin/tests/p4_owner_segments_review.rs#L56)

> When inner is true, s moves into drop.

The judge reported “s moves on only some of the ways over L56”.

The true inner arm requires outer. After this drop rustc rejects the read with E0382. The outer else can use s even when inner is true.

L56 E0382 · L59 accepted

### 89. Page · [one_line_nested_if_return_1534 L22](../../../rustviz-plugin/tests/one_line_nested_if_return_1534.rs#L22)

> When s2.is_empty() is true, s2 moves into drop.

The judge reported “s2 moves on only some of the ways over L22”.

The inner test is reached only when c is true. The inserted read gives E0382 after drop and succeeds on the outer else. Stating just the result of the inner test loses the outer condition on this shared row.

L22 E0382 · L22 accepted

### 90. Judge · [boxed_closure_borrow_1104 L53](../../../rustviz-plugin/tests/boxed_closure_borrow_1104.rs#L53)

> r borrows v immutably. v stays borrowed until m is dropped on L57.

The judge reported “m isn't used any more; r keeps the borrow of v”.

The boxed closure captures through r. On L56 rustc gives E0505 for moving v, and accepts dropping m before the move. The normal Box drop is in runtime bb3.

L56 E0505 · L56 accepted

### 91. Page · [geometry_routes_staged_exit_plain L3](../../../rustviz-plugin/tests/inline/geometry_routes_staged_exit_plain.rs#L3)

> When left is true, x moves to v.

The judge reported “x moves on only some of the ways over L3”.

The break with x needs choose as well as left. E0382 follows the move there. The return path can read x even if left is true.

L3 E0382 · L4 accepted

### 92. Both · [1653_or_pattern_unreachable L37](../../../rustviz-plugin/tests/known_bugs/1653_or_pattern_unreachable.rs#L37)

> else_pair.1 may have no value yet.

The judge reported “L37-38: on the ways a program can take else_pair.1 has its value”.

The pair started initialized. Reading field 1 at L38 gives E0382 while the untouched bool in field 2 is readable. The possible move in the other alternative is missing from both accounts.

L38 E0382 · L38 accepted

### 93. Page · c2__iter_word_count L11 (reader program)

> pairs holds a Vec that borrows text and what word points to.

The judge reported “L11-12: pairs borrows what word points to on no path here”.

The Vec already owns the pairs on L12. The earlier word has gone out of scope (E0425) and the new word is not bound yet. The text String is the live source. Moving it here gives E0505.

L12 E0425 · L12 E0505 · L12 accepted

### 94. Page · [lets_chain_borrow_and_copy L8](../../../rustviz-plugin/tests/learner/lets_chain_borrow_and_copy.rs#L8)

> name isn’t used on this branch, so the immutable borrow of form.name ends here.

The judge reported “on a way over L8 to L9 rustc still has this loan of form.name”.

This release goes to the failure of the age pattern. The caption says this branch on the very test row without identifying the outcome. Rustc reports E0505 for moving form in the next test because name will be used on L11. The else probe gets only a later moved-value error.

L9 E0505, E0382 · L11 E0505, E0382 · L13 E0382 · L15 accepted

### 95. Page · [s1_lifecycle_paths L63](../../../rustviz-plugin/tests/s1_lifecycle_paths.rs#L63)

> After the last pass, o goes out of scope.

The judge reported “o's scope ends on L63, not on L63”.

The loop binding belongs to one iteration. The continue path has moved its payload (E0382 before L58). It remains readable before L63 on the other path, then leaves scope. L64 gets E0425. Saying after the last pass for the iteration binding conflates its exit with the end of the loop.

L58 E0382 · L63 accepted · L64 E0425

### 96. Page · [for_moved_mut_binding_1511 L30](../../../rustviz-plugin/tests/for_moved_mut_binding_1511.rs#L30)

> The loop borrows b mutably. b stays borrowed until h is dropped on L30.

The judge reported “behind L30 the borrow is still in force: a hidden value, h keeps it”.

h is _17 of type &mut String. It needs no drop. Rustc rejects reading b in the loop with E0502 and permits a fresh mutable borrow afterwards. It is the array iterator _9 that has a destructor in runtime bb8.

L31 E0502 · L31 accepted · L33 accepted

### 97. Judge · [match_result_replaces_parameter L17](../../../rustviz-plugin/tests/learner/match_result_replaces_parameter.rs#L17)

> The temporary String gets a String.

The judge reported “it doesn't name the_temporary_String: nothing in it goes from shorten to the_temporary_String”.

The call at bb1[9] gives the String _7, dropped in runtime bb5. The type probe succeeds and title has already moved (E0382). The receiving temporary is named.

L17 accepted · L18 E0382

### 98. Judge · [fnonce_call_value_tail_1526 L38](../../../rustviz-plugin/tests/fnonce_call_value_tail_1526.rs#L38)

> s7 owns a String.

The judge reported “rustc rejects `let _ = &s7;` behind L38 (E0382)”.

The closure owns s7 on entry and returns it by moving field 0 at bb0[0]. The inserted borrow succeeds inside the closure and fails with E0382 outside at L39.

L38 accepted · L39 E0382

### 99. Judge · [1678_closure_shared_capture_read_before_call_b L4](../../../rustviz-plugin/tests/rv3_issues/1678_closure_shared_capture_read_before_call_b.rs#L4)

> owned owns a String.

The judge reported “rustc rejects `let _ = &owned;` behind L4 (E0382)”.

The closure owns the captured String on entry and moves its field 0 at bb0[2]. Rustc accepts the borrow before drop inside. E0382 on L5 describes the outer owned.

L4 accepted · L5 E0382

### 100. Judge · [tuple_let_chain_971 L16](../../../rustviz-plugin/tests/edition2024/tuple_let_chain_971.rs#L16)

> g moves to the temporary (String, String).

The judge reported “g goes into , to y, not to the temporary (String, String)”.

Rustc moves g at bb0[2] into the tuple construction. The remaining field of _3 has an elaborated drop. The body can read y as a String and cannot read g (E0382). The judge skipped this real intermediate value.

L16 E0382 · L17 E0382 · L17 accepted
