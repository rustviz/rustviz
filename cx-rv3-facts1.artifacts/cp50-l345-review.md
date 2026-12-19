# Incoming event review, Links 3 to 5

Re-read the supplied keys from rustc and the reached panels. review-handoffs.py v49 with the three cp50-lN-handoff.tsv files produced big/cp50-l345-trace49.txt and .stats (75 keys, 19 bodies, 66 cited and 34 other targets). E denotes a selected event, R nearby raw operations, M a cited pointer target, A another reached call, dot or arrow. These are open questions for the product and reader. They do not earn credit here.

## Shared inputs and the lifetime of a loan

* closure_captures_whole_array_even_when_indexing_one b3. bb4[6] and [8] reborrow indices 0 and 1 of *_6, loans 1 and 2, end bb4[9]→[10]. Marks 20 and 24 start the outer arr loan. 27 and 31 name two references, without saying which element each borrows. Missing distinctions.
* match_on_borrow_binding_1235 b5. v[0] on 73 covers lending to Index, not the next bb21[1] reference _59 from *_60. The latter supplies &v[0] to formatting.
* pattern_fixes_1169_1181_1177 b25. 145 gives the tuple's arity and drop. The results from bb31[7] and bb32[1] move into slots 0 and 1 at bb33[0]. At bb35[1] the tuple is lent to borrowed through _37 until bb35[3]→36. Missing both contributions and this loan.
* pattern_ref_into_call_lenders_1368 b17. 441 introduces the reference for s6. 442/443 describe the two argument loans on a6 and b6, separate from loan 7 of the Some field through *_6 which ends at bb7[5]→8 after push.

## Wording for two borrows, and path prefixes

* one_line_nested_if_return_1534 b11. Loans 3 and 4 of s2 at bb8[4] and [8] go to different parameters of longest on the else edge bb3→8. Both end bb9[2]→[3]. Marks 128 and 142 repeat two indistinguishable starts and ends. Distinguish the two formal inputs or state both together.
* repoint_review b9. Marks 320/449. The two inspect calls straddle the store to n. Loan 2 starts bb2[5] and ends on bb2[7]→3, loan 3 starts bb3[7] and ends bb3[9]→4. Caption order separates the starts from their calls. Both of these cases belong with C379 and the repeated-sentence work.
* holder_occupancy_q_occ b5. bb6[11],[15], marks 87,95,119,120. rv3_call_holder_review b33 bb19[6],[10], marks 559,569,743,746. rv3_call_holders b35 bb6[9],[13] and bb9[11],[15], 288,297,305,316,331,333,336. The names of choose, pick, repoint and their slots are present. “On this path” on an unsplit mark can be read as conditioning an argument on a test that follows its evaluation. Verify the exact condition, including earlier divergence, before credit. Repoint also takes &mut left.

## Moving through a temporary

* basic_match2 b4. bb2[9] takes y, bb2[10] packs slot 1. 56 asserts “The assignment to c uses that value.” But only bb6[3] moves that slot into c (62). bb4 takes the whole tuple into z (70/74). Condition both deliveries at source. The independent sample C005 specifically selects the move into c, stated at that destination. It does not test this source claim.
* loop_break_value_cond_receivers b4. bb5 true exits the earlier loop. The second loop increments n before bb14 tests it against 6. Six marks 86,91,93,94,97,110 assert “When n == 3 and n == 6” on transfers through bb15[2],[4],[5] and bb16[4],[6]. Both tests passed at distinct times. This belongs in the timing review.
* anonymous_copy_source b3 bb1[5] Some(c), ctor_let_950 b11 bb0[3] W(g), ctor_scrutinee_807 b14 bb0[3] Ok(a). The move to the new binding is stated. Keep the aggregate open while the identity of the enclosing constructor and its single member are implicit. literal_elem_binding_1281 b6 bb1[4] (t, 2) and bb2[5] copy to m. Mark 59 names the type of m and its formatting loan. Its source, the copied slot 1, still needs stating.
* ctor_let_950 b12 and b13. 73/83 say b and d moved, 78/88 give a partial drop. Missing the relation bb0[4]→[5] into the second field of W2. value_not_resource_1163 b14/b15 bb0[4]→[5] similarly, 191/199 state lost usability of p and its non-Copy type. Neither identifies the destination Q.b or W.1.

## Links 6

The additional cp50-l6-handoff.tsv has 76 keys in 13 programs. review-handoffs.py on v49 reproduced 76 event locations in 16 bodies and the texts at 16 reported targets (big/cp50-l6-trace49.txt and .stats). In each body there are two conditional storage ends with one “On this path” dot. For let_chain_with_nested_match_in_condition b3 bb8→11 and bb8→9 lead to bb12[0] and bb14[0]. For or_pat_inside_let_chain b3 bb7 None→13 vs Some→8 leads to bb14[0] and bb17[0]. Both drop s or x after the first pattern succeeded. In loop_value_returned_1171 b4 the two ended slots at bb7[0] and bb8[0] have different drop status because one path broke with line. The two statements on 197 have indistinguishable path words. For the guard examples the two ends concern reference slots, not two resources. See E lines containing ScopeEnd in the trace for each pair of cuts. Retain all as open.
