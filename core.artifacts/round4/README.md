# What the page says after repairing the judge

All product changes below use the same 4,706 inputs. Counts are statements / programs. Raw means objections from the supplied check. Matched and frozen apply the two earlier sets of compiler proofs. Repaired applies the six additional proofs documented [here](../judge/README.md). None of the four tests changes with the pages. `type_names_itself` is drawn and fails to compile in the supplied check's combined file. Each row includes the breakdown, SVG and structure results in `results.json` and a record of changed objections in `disputes.json.gz`. A changed caption counts as an exit and an entry.

| Product | Raw | Matched | Frozen | Repaired | Undecided |
|---|---:|---:|---:|---:|---:|
| [Written operations](../judge/README.md) | 6720/2203 | 4676/1589 | 3855/1252 | 2098/812 | 7357/1504 |
| [Test edge only, trial](patterns-trial/results.json) | 6395/2114 | 4393/1472 | 3575/1126 | 1831/687 | 7597/1516 |
| [Outcome of a binding](patterns/results.json) | 6449/2134 | 4407/1474 | 3586/1127 | 1836/687 | 8452/1534 |
| [Move paths only, trial](moves-trial/results.json) | 6435/2131 | 4393/1471 | 3572/1123 | 1822/681 | 8459/1536 |
| [Move operands and paths](possible-moves/results.json) | 6435/2131 | 4393/1471 | 3572/1123 | 1822/681 | 8459/1536 |
| [Receipts and exits, trial](places-trial/results.json) | 6254/2103 | 4217/1427 | 3396/1069 | 1644/626 | 8182/1373 |
| [Receipts and exits](places/results.json) | 6254/2103 | 4217/1427 | 3396/1069 | 1645/627 | 8182/1373 |
| [Entry to the binding](binding/results.json) | 6200/2081 | 4163/1402 | 3342/1043 | 1591/598 | 8173/1372 |
| [Last carrier at the destructor, trial](holders-trial/results.json) | 6246/2105 | 4223/1433 | 3402/1075 | 1651/632 | 8173/1372 |
| [Bind pins to surviving arrows](holders/results.json) | 6246/2105 | 4223/1433 | 3402/1075 | 1651/632 | 8173/1372 |
| [Checked drop and surviving destructor](drop-live/results.json) | 6246/2105 | 4223/1433 | 3402/1075 | 1651/632 | 8173/1372 |
| [Last use of a tied lifetime](tied/results.json) | 6193/2101 | 4168/1423 | 3347/1065 | 1596/622 | 8170/1370 |

## Which way did the pattern go?

In 17, 85 and 94 an end on the test line was missing its condition. For example, in `lets_chain_borrow_and_copy` the loan through `name` ends on the way on which `let Some(age) = form.age` fails. The copy to `age` on that same line requires success. The test runs before either result is known. [Picture](patterns/rv10-chain.png).

Rustc has a separate pre-binding block for each successful candidate, with a real and an imaginary successor. In the source table propagate the possible outcomes through the pattern's instructions in reverse order. Mark the edge on which one outcome becomes certain. Retain that outcome through the binding instructions. The body has its own arm and, for a chain, its own condition.

The first trial labelled only the deciding edges. It also let that condition choose where the destination arm starts. That lost 41 dots and five stretches of line. The correction keeps the written destination and the result of the test separate. The final counts are back to 125,012 dots, 173,555 lines and 48,551 arrows. All 63,740 reachable source markers agree. All three bad marker placements are caught.

[Compare the claims](../tools/claim_changes.py) across all files, including multiplicities. There are 2,952 newly conditional claims, 342 different phrases and 13 further instances of the same claim with another condition, in 877 programs altogether. [Check](../tools/pattern_outcomes.py) by locating the exact text in the input, the choices and candidate blocks in a separate compiler dump and the event or edge on the mark. This reads no arm labels from the table. Stop at a repeat of the decision in a loop and allow any alternative in an or-pattern. [2,767 successes and 540 failures](patterns/pattern-grades.json) agree. That proves the inner outcome. An outer condition can still be needed on the same line.

The extra instances expose 12 duplicate receipts on calls whose result is bound by a pattern and one repeated end in `question_map_err`. They used to agree in both claim and condition. Check these at the producer of each event. Of 17 new objections in [the repaired count](patterns/disputes.json.gz), seven concern newly qualified ends, nine concern destinations on single-line nested branches and one concerns an unchanged drop of a temporary in `generics_stack_limit`. Net changes are −265 ends, +2 destinations and +1 drop. Confirmed falls by 813 and undecided grows by 1,095. The check for the pattern outcome is independent of these category changes. It does not decide the location of a receipt, the identity of a loan or whether the reader needs two conditions.

## Why might a value be missing?

In 54, 61, 81 and 92 an or-pattern can move one field or another. A real edge still has the second field. At the join rustc considers a second, imaginary predecessor too. The reason for a missing field used to travel only over the first kind of edge.

The table now runs a rustc analysis on move-out indices using the same drop-flag effects, assignment-on-return edge and checked joins as the initialization bits. This replaces the separate list of moves in the reference-store analysis. Each reason has an exact instruction, which might have no node on the drawing graph. The reassignment test checks that a write kills the previous reason. The join test checks that the other field is still present on the real way in.

The first trial listed each path as an operand. In `[front, _, rest @ ..]` on an array of length 16, rustc splits `rest` into 14 disjoint paths. The page should name the two moves. The final version keeps the 15 bits, the two operands and the hole. One new test checks all three facts. The strict count did not detect this defect.

- [Match the earlier E0382 evidence](../tools/check_move_changes.py) to [the new claims](possible-moves/move-check.json.gz). All 74 now give the field and line as a possible move.
- [Check all 194 changed move states](../tools/probe_move_changes.py) on [fresh copies](possible-moves/move-probes.json.gz). For 188 states, the 276 named parts gave a moved-value diagnostic with the relevant site, including a move of an enclosing object. For six array states the 12 parts are expressed by descriptions. Rustc rejected borrowing the whole and the compiler dump confirmed each exact element or subslice operand. These checks prove a move can reach each place. They do not by themselves distinguish "may" from "always".
- [95 old objections left and 81 arrived](possible-moves/disputes.json.gz), all about state between statements. All 81 new ones in 25 files have a matched move on a compiler-only path as well as a rejected read. For instance the page now says `u.0 or u.1 may have moved` and the judge objects that `u.1` did not move on the real path. This remains in the count. Undecided grew by seven, confirmed by four.
- The two changed no-drop captions name both ways of moving `a`, in the pattern on L5 and on L9 in the checked but dead alternative. The two lost headers, four dots and two pieces belong to the generated `closure` in `approx_async_135` and `shapes/cr_p06_async`. The moved operand on entry there is field zero of the coroutine. Rustc's `TerminatorKind::edges` for `Drop` omits the coroutine cancellation successor. Its cleanup receives no move reason in this analysis. There was no drop of the environment there in elaborated MIR. The named argument still has its column.

## Where does a name start or finish?

[Pictures of 64, 72 and 68](places/written9-shots-positions.png).

- The assignment to `engine` in a match arm is on L4. A replacement can evaluate the right side over several lines. Use the assignment's own end from HIR. Its surrounding match or block can finish much later.
- `s3` exists on L9 at the end of its initializer. A compiler store before then can be on the other side of a fork inside the initializer. Give the result column its own earliest row and contract the graph up to that row for the binding and its fields. The source column can still show an operand leaving its scope. The tooltip of the arrow follows its departure.
- The pass ends on L25 for `product`. In 95 a test on a second `Option` was choosing "After the last pass" on the enclosing loop. Check which desugaring the discriminant belongs to. A `continue` can also emit no instruction. In that case the marker before the jump locates the cleanup on that way. `o` now leaves on L58 or L63.
- Keep the condition of the original call together with the result through a binding. A call and its result have distinct positions. [Two calls of the same function](places/written9-shots-calls.png) can both come to the same dot. The trial lost three function signs in two programs because the SVG layout identified them by function name. Placing each sign restores the count of 19,318 and the final XML audit is clean. The extra disagreement in the final trial is about destruction.

[Check the 20 regressions](../tools/check_placement.py) by MIR location and operand ordinal. [All 11 assignments and nine transfers](places/placement.json) agree. The example for multiple conditions in `conditions.py` now follows the receipt on L11. It checks the same two MIR instructions by identity. Both source runs matched all 63,740 reachable markers and detected all three planted errors.

There are 446 fewer dots, 1,098 fewer line pieces, 184 fewer brackets, 275 fewer branch lines and four more arrows than before this change. The main losses are pieces for destinations inside their own initializers. The count of probes matched to solid lines grew by 270 to 146,143. Two more state disagreements on those lines both conflict with the inserted move on the next trip around a loop. The seven word disagreements persist. The separate lifetime check still objects to 194 columns and 194 names.

In the [new review](places/disputes.json.gz) there are 72 fewer destination disputes, 34 fewer about borrow endpoints and 11 fewer about changed reasons. Scope placement is worse by 14. In particular `arm_value_after_early_exit_1501` shows a scope ending for a binding that was never reached. The compiler opened the storage before evaluating the initializer. Check this difference next.

### Entry to a binding

A storage close counts as a scope end only if a name has entered scope. For a local with an initializer the table now uses rustc's bit for a past initialization since the last storage end. For `let engine: String;` the declaration itself is sufficient. The regression test compares both paths of each form.

[Trace changed scope marks](../tools/scope_changes.py) independently back to a definition using the events and edges from the compiler dump. [243 removed events](binding/scope-changes.json.gz) in 209 programs include 238 with stores on other paths, two with no store in the function, and three in async cancellation. No store reaches the first 240. The last three have a path in `TerminatorKind::successors` through the extra cancellation successor of a `Drop`. The dump keeps these paths. The initialization analysis uses `TerminatorKind::edges` (rustc_middle/src/mir/terminator.rs, 743–751 on this nightly), which tracks only the normal and unwind successors. No definition reaches those three closes along those edges. Post-elaboration, the additional cancellation edge is absent. All 243 storage ends stay in the inventory.

The visible difference is 238 fewer scope claims, three fewer dots and two fewer headers. The missing columns `wv` and `v` were never bound. Their initializers exited at a `return` inside `vec!`. The 250 receipts on changed marks retain their values. [Scope disputes](binding/disputes.json.gz) fell by 54, with one destination disagreement replaced by another. The raw counts lose 175 confirmed and nine undecided. The seven structural properties, insertion comparison and SVG audit show no new problems.

[Which columns disappeared?](binding/written10-shots-never.png) In `rv3_issues/1774_vec_macro_diverging_element` the second element returns from the function. The first element has moved into a temporary that gets dropped. Nothing reaches `v`. The column for `v` has gone. The second example on the page has a panic in the first element. `t` never moves and `pv` had no column before this change either.

The [header check](../tools/columns.py) compares 25,588 MIR locals whose names match their source bytes in 4,606 programs, tracking both old and new pages. The [full results](binding/columns.json.gz) include every omission. Two names in two programs lost headers and none gained one. In total, 12 names without any store and four with stores only off the normal paths have no header, in ten programs. The two declarations without a store that do have a header are `let unused: i32;` and `let foo: Foo<()>;`. They create names without initializers.

There are 291 other local IDs with no direct root header, unchanged. These comprise 243 internal references for guards (178 identified explicitly by a dereference on the header), 28 arguments in functions marked `rustviz: hide`, eight async wrapper arguments with corresponding names in another body, five generated `for` locals and seven locals from macro expansions. The raw count includes names from a macro definition in the same file where the debug span also matches.

## Which value is dropped?

In 55, 69 and 96 a pattern binding or loop variable stood in for the value that is dropped. Rustc can keep a loan in force just because it must be able to destroy an unnamed owner. The same origin can also occur in a reference to a part of that owner. At the release point use the specific place at the MIR `Drop` that needs this origin. Say "until" only if the same point ends the restriction on every way and the destructor survives elaboration. A `for` iterator keeps its place ID and is called "the loop".

The [separate check](../tools/drop_holders.py) starts with the loan index in a caption, looks for reachable compiler releases and compares places with both versions of the MIR. It does not consult the product's table of endings.

- [Before](holders/before.json.gz) there were 122 occurrences in 52 programs. 95 matched, 16 named the wrong value and 11 differed in position.
- [After](holders/drop-holders.json.gz) there were 185 occurrences in 90 programs. The 16 errors are corrected. 95 name the same binding as before on the same line, 19 name the iterator and 58 name other temporaries. Exchanging the owner for the lender fails in all 183 cases with one exit.
- All eleven flagged positions, unchanged, are assignments. The old value is destroyed after evaluating the right hand side. Rustc puts the replacement `Drop` on the left hand side. The page uses the end of the assignment from HIR. See e.g. the two assignments to `h` and `k` in `assign_branch_struct_fields_1483`. The records include the source from the first to the last line.
- The other two releases have an extra way out in the compiler dump. In `learner/async_question_never_run` the loan of `left` ends at bb12[6] or bb56[2], both for local 14. The coroutine drops that saved local at bb10[6] in the elaborated body, state 3 field 2. The corresponding locations for `right` are bb34[6] and bb53[2], local 45, dropped at bb24[6]. The extra cancellation route of a drop is absent after elaboration. These two remain separate from the 172 matches.

The [new disputes](holders/disputes.json.gz) include 61 new holder objections in 37 programs. The 61 names all match the actual destructor, ten iterators and 51 other temporaries. 48 objections ask whether the loan lives *after* the statement, nine expect the names of additional users, three find a different live reference and one finds an intermediate container. For example, `let r = &c;` on L3 creates loan 0 of `c`. The result of `r.borrow()` on L5 is the `Ref` in local 12 whose destructor still needs loan 0. The `RefMut` on L4 in local 7 keeps a separate loan 1. The assertion that `r` is still in use after L3 is correct and agrees with the page. One old objection about `n` disappeared. Two destruction disputes on async marks changed wording while keeping the same objection. All these results stay in the counts.

### Where does the arrow come from?

In the [first trial](holders-trial/results.json) the independent structure check reported 74 arrow causes with no supporting transfer, in 42 programs. All 74 were releases at actual drops of temporaries. The property now also **requires** these arrows. It checks the active origin, place ID and blocks after drop elaboration. Hiding the arrow of a loop iterator left a pin at its hidden end and 16 additional columns. The second trial creates that pin only for an arrow that reaches the page.

I checked the [final arrows](drop-live/drop-returns.json.gz) from both endpoints in the drawing against the BorrowSet, loan end and both drop instructions with [this script](../tools/drop_returns.py). The first version of my script missed two causes on one arrow with a shortened ID in `learner/mutex_while_let_temporary`. Both arrow checks now read the mark kind directly. This adds one to the count of back arrows relative to the ID heuristic on this page set. The judge is unchanged.

There was one wrong arrow in [both trials](holders/drop-returns.json.gz). On the [opaque iterator page](drop-live/written13-shots-opaque.png) rustc holds the borrow until the cleanup of the hidden iterator. There is no destructor after elaboration. Using the last named binding `word` gave the wrong endpoint. The last carrier remains the iterator, the page keeps the dot for the end of the loan of `words` and there is no promise of a destructor.

In the final check 121 releases share 114 arrows. All 47 from bindings and all 74 from temporaries match the compiler. Starting from the visible dots and the two compiler dumps independently required the same 121 releases. All 121 exchanges of the two endpoints fail. In the [pictures](drop-live/written13-shots-drops.png) the return on L8 of the first example now comes from the `Ref`. The last loop of the second example has no new column for the iterator. Relative to the entry-to-binding change the final pages have 52 more arrows, 12 fewer dots and the same number of columns and line pieces.

The independent lifetime audit flagged 421 places, up from 388. The extra 33 in 33 programs are the retained IDs for "the loop". The [identity check](../tools/guard_identity.py) traces them back through rustc's iterator operations. It detected all 33 wrong identities and all 33 changes of name.

## Which use keeps the restriction in force?

In 31 [L70 exchanges the two references](../../../rustviz-plugin/tests/borrow_end_nll.rs#L70). After L71 only `m2` is live. It points into `u`. The lifetime of `w`'s loan is still tied to it. [On L72 both arrows now come from m2](tied/written14-shots-swap.png). [Rustc](tied/swap-queries.json) rejects a new mutable borrow of either owner after L71 with E0499, citing the use of `m2`. Both succeed after L72. Both also succeed after L71 when the use on L72 is removed. [Compile these probes](../tools/check_swap.py).

The constraints used for these explanations come from rustc's `subset_base`. Rustc emits the outlives constraints here and propagates their values through connected components, including across assignments. See `rustc_borrowck/src/polonius/legacy/mod.rs` (emit_outlives_facts) and `rustc_borrowck/src/region_infer/mod.rs` (propagate_constraints). For an actual restriction in force without a live value carrier, the core now records the chain to an origin demanded by a live variable. Only restrictions and their ends use these ties. A tie alone cannot establish what a store receives, what a reference points to or what a function returns.

- [Verify chains](../tools/nll_ties.py) from separate `rustc -Znll-facts` compilations. [All 585](tied/ties.json.gz) in 46 programs match the BorrowSet index, issue point and origin, each outlives constraint, the origin in the type of the last variable, and a path to a use or drop without a redefinition.
- [Check all 12 changed limits](../tools/tie_changes.py) by inserting a use before their last line. [All 12 diagnostics](tied/check-ties.json.gz) cite that line, with seven E0499, three E0502 and two E0505. In eleven cases a gap follows. The conflicts disappear there. In `repoint_review` the independent E0596 for immutability remains on both sides of L74.
- The twelfth is the end of the block. [Both new objections](tied/disputes.json.gz) concern `other` in issue 1734. A closure refers to the earlier value of `r` and `r` then receives `&other`. Rustc rejects moving either `s` or `other` at the end and cites the destructor of `m`. [Explicitly dropping m first](../tools/check_tied_drop.py) makes both moves [compile](tied/closure-tie.json). This brings the count of [claims about destruction keeping a loan live](tied/drop-holders.json.gz) to 186, with 173 exact matches, the same eleven assignments and two extra cancellation paths.

Across the 4,706 programs [14 change](tied/claim-changes.json.gz). There are 19 fewer dots and two more arrows. 57 end disputes go away. The duration and holder groups each grow by one. No new structure, insertion, lifetime or geometry failures.
