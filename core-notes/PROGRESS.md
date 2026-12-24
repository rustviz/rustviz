2026-12-23T22:25:28Z Read 00-task.md and handovers. Starting on 4e69977a. Host .git is read-only, using GIT_DIR=/home/cyrus/.local/share/stevedore/machine-20261222/runs/j7307-g1/core.git with the same worktree. Baseline counts and build, then words and graph boundary, core facts from rustc, all tests and independent checks.
2026-12-23T22:26:38Z BLOCKED PUSH. Please import /home/cyrus/.local/share/stevedore/machine-20261222/runs/j7307-g1/core.bundle on a machine with push rights and push refs/heads/cx/cx-rv3-core or provide a writable checkout Git directory. Host git switch fails with Read-only file system on /home/cyrus/.local/share/stevedore/worktrees-20261222/j7307-g1/.git's external metadata, no local commit possible there. Using GIT_DIR=/home/cyrus/.local/share/stevedore/machine-20261222/runs/j7307-g1/core.git. steve push origin 75a76f07a8f72f939ae5fb5fb62357eeca510a09:cx/cx-rv3-core refused, git rev-parse exit 128 fatal Needed a single revision. I will refresh the bundle, include core-notes and retry each step. Baseline built and all counts in core.artifacts. Plugin 76846 lines, foundation 49321. Questions 45,12,46,31,237. Other account functions deciding facts 277 of 501. Design read.
2026-12-23T22:26:38Z 6894577e0236c375fd5b0337decb6f1f61138736 Keep the core handover and measurement log with the branch
2026-12-23T22:29:34Z Compile the approved wording as a stable Rust crate with typed inputs
2026-12-23T22:29:34Z 8d0652b95daad35bd67a2938b74fcbca8f249dcd Compile the approved wording as a stable Rust crate with typed inputs
2026-12-23T22:30:30Z 03-pushing supersedes earlier notes. Thanks, HEAD on cx/cx-rv3-core in RUNDIR/core.git. 02 received. Raw events and states for every MIR place, then one list of removals, initially empty. Static, NoValue, RestDropped, NeverRuns and PathEnds use existing approved 28,6,22. We will measure variants, actual forms, and branches.
2026-12-23T22:32:10Z For debate 01. Points and edges yes. The relation for a place needs type and access mode. With identical initialisation, non-Copy field, loans and liveness, drop(s.0) depends on whether S implements Drop (E0509). A never-assigned immutable binding can be assigned, a moved-out one cannot (E0384), so ever-initialised also matters. Activation is separate from kind. 14 small rustc checks in core.artifacts/probes/boundary.tsv. Starting the graph, dataflow and drop elaboration now.
2026-12-23T22:35:04Z Index MIR points, normal ways and typed places once per body
2026-12-23T22:35:04Z c867d270eb9ccedbb0ec594c36063fbba0a354d9 Index MIR points, normal ways and typed places once per body
2026-12-23T22:41:34Z Reproduced rustc assertion 'Tracking borrow behind shared reference' twice in three direct core tests. My query passed untracked MIR reborrows to places_conflict. Only members of the actual borrow set belong there. Corrected.
2026-12-23T22:44:34Z Read instructions, values, loans and elaborated drops by point and normal edge
2026-12-23T22:44:34Z 9c46b974e9d6dbaa26664da521b11df92f4aaaf2 Read instructions, values, loans and elaborated drops by point and normal edge
2026-12-23T22:48:44Z 05 and 07 received. Implementing the settled 30 fact kinds, first on the debate programs and then Book. Exact MIR references and constraints have separate relations. Resolving the endpoints of a transfer across single-use storage on its entry before any mark, then four whole-entry removals as in section 8. I will publish the entry inventory and page links so the independent checks can also address them.
2026-12-23T22:49:36Z Separate reaching references from live loans and moved paths
2026-12-23T22:49:36Z da18ef77836e6c2468a5074d69039a94c233439a Separate reaching references from live loans and moved paths
2026-12-23T22:52:37Z Inventory detached instructions and recover saved locals from coroutine layout
2026-12-23T22:52:37Z ba35051e7608bfe7c59a241647dc1df3de1f085e Inventory detached instructions and recover saved locals from coroutine layout
2026-12-23T22:55:01Z Index common borrow ends, last named carriers and limits per incoming edge
2026-12-23T22:55:02Z 9900f602ffd23d659c8816d4ee170114302ab91e Index common borrow ends, last named carriers and limits per incoming edge
2026-12-23T22:58:41Z Record region chains and signature ties separately from addresses
2026-12-23T22:58:41Z 19ee081488c7f3dcadcfcfb1e231ea3ce91c285b Record region chains and signature ties separately from addresses
2026-12-23T23:02:05Z 07 received. Replacing earlier 28 and 30 with the new 26 and fields exclusively. The pinned outside set is ready. Early whole-program inventory mode first, which will count unknowns/26 as recommended. Ten debate programs have already passed location inventory.
2026-12-23T23:02:05Z Place events by source binding and branch, qualify only ambiguous rows
2026-12-23T23:02:05Z 0ca9c44225a2836da31b8583f0eb0714474ea2e5 Place events by source binding and branch, qualify only ambiguous rows
2026-12-23T23:04:32Z 08 received. Starting full pinned compiler-only inventory on 26009 inputs using 22 and note limits. Programs are never run. Debate and suspend: 11 read, 18 bodies, 412 normal points, 90 cleanup, six check-only, 59 region chains, zero gaps, seven saved locals.
2026-12-23T23:04:32Z Expose a whole-program compiler inventory with counts and an optional full table
2026-12-23T23:04:32Z e413a2edfa8e2c750b66768f05ebed7263478c5a Expose a whole-program compiler inventory with counts and an optional full table
2026-12-23T23:06:24Z First outside pass produced errors including compiler panics and signal exits. Repeating them before inspecting as requested in inbox 01. 08 and 09 received.
2026-12-23T23:10:32Z Outside set first pass and repeat. 26009 candidates, rustc rejects 12065 and itself crashes on 10. On 13934 accepted, 13851 complete inventories, 42 borrow-conflict panics, 35 unknown saved fields, 2 too large, 4 hit limits. Repeated all failures before investigation, one driver timeout cleared (13852 complete). 685680 region derivations with zero missing paths, 156 inline assembly instructions. Received 10, 11. Checking causes next.
2026-12-23T23:12:37Z 10 confirmed 57 templates. Gaps for maintainer: Box move out in box_move_out.rs leaves just allocation, no word for allocation dropped (shall fill T=allocation?). 16 missing the unknown-size case mentioned in design. Inactive borrows carried by an owner under a shared borrow can bar 'can read', but every shared form in 5 has that. Would propose one shorter 5 with no can. Signature 20 has only two inputs, assuming a signature with one tied input can be covered by 1 or 5 without claiming an address. No additions planned unless decided.
2026-12-23T23:13:46Z Rechecked 77 cases after fixing thread-local comparisons and mapping generated drop fields and futures. 77/77 inventories complete. Now 13929, two early size limits, three CPU limit signals on dev build to investigate. Synthetic TLS and flag regression and 20 other core tests pass.
2026-12-23T23:13:46Z Track drop flags and futures saved by rustc and compare thread-local pointees
2026-12-23T23:13:46Z 3afe9b9433f13f533645cb1dc18de047ab325d29 Track drop flags and futures saved by rustc and compare thread-local pointees
2026-12-23T23:16:14Z Keep all 57 wordings in the stable crate and exercise every template from typed claims
2026-12-23T23:16:14Z 54f61d0efc1f54e690625d8d6c5dede0b86a0160 Keep all 57 wordings in the stable crate and exercise every template from typed claims
2026-12-23T23:18:20Z Separate graph layout from the old facts without changing its geometry
2026-12-23T23:18:20Z e994143e7b5e7e6a2a927bc30b5ed295d37bcff9 Separate graph layout from the old facts without changing its geometry
2026-12-23T23:22:14Z Received 12 and going ahead with first pages. Huge derive Debug passed in release. Saturating-casts pair reach 2 GB while keeping reaching moves for 33938 MIR points and 18417 places, attempted shared storage before 12, other two initial TooLarge. Early graphs for the debate and blind sets next.
2026-12-23T23:23:22Z Retain both operands of a transfer and share unchanged local histories
2026-12-23T23:23:22Z a595488e8514bc57de0efcacbb388c5ec50aaf6d Retain both operands of a transfer and share unchanged local histories
2026-12-23T23:25:19Z Received 13 and enabled the unread note indicator. 25 core tests pass incl. both a and b on 01_either may be borrowed until L11, and a joined missing value until its guaranteed reassignment.
2026-12-23T23:25:19Z Compute continuous restrictions and guaranteed refills by edge
2026-12-23T23:25:19Z ec4e9fb6521637291d694f46f7d7a5b21a6cbe30 Compute continuous restrictions and guaranteed refills by edge
2026-12-23T23:38:08Z First new graph projections only, with captions and a separate list of arrows: 35/35 accepted debate, blind, special and extra programs, 8 refused twins, zero missing mark texts, 154 resolved arrows, 20 unresolved (16 across an unnamed intermediate, 4 at an ending). 360 dots, 363 strokes, 88 headers with text. Looking at the pictures found early uninitialized lines, a stale borrowing claim and a scope/dropped end absent after a move. Fixing, then full page integration.
2026-12-23T23:38:08Z Project operands, drops and edge states to captions before the graph is laid out
2026-12-23T23:38:09Z d84c41feed9e28a16d9237effe1e760bd4c1bb2f Project operands, drops and edge states to captions before the graph is laid out
2026-12-23T23:46:46Z Trace projected operands through temporaries and keep scope and drop ends distinct
2026-12-23T23:46:46Z 75d939d09bb064df9920622e9f3d57e8dedb6ca4 Trace projected operands through temporaries and keep scope and drop ends distinct
2026-12-23T23:52:06Z Received 14-16. First point survey on all 4,485 programs compiled without one failure. 712,580 questions, 633,804 same answers, 1,583 disagreements (812 E0382 move, 342 E0594/E0596, 212 false reports of invalidated, 56 refused E0499/0502/0503/0505/0506, others in core.artifacts/answers/first.json), 46,673 different-line refusals, 18,068 unreachable, 12,196 unmapped (includes nonlocals that name functions, missing field projections and dead else), 252 other codes. Independent marker copy, no answer seen in driver. Will compare unchanged pages too. Reproduced one CPU limit and nine orphan arrows on 220. First cause eliminated by requiring all reaching definitions, including unknown and invalidated, to agree. Corrected implicit while break and negation. Next: one place per line by section 10.
2026-12-23T23:53:24Z Keep all address alternatives, follow aggregate results and label the actual switch operands
2026-12-23T23:53:24Z 93012f13562f401f449808471d5833a1d0c6fddd Keep all address alternatives, follow aggregate results and label the actual switch operands
2026-12-23T23:53:24Z Compare statement boundaries with all 712580 independent rustc answers
2026-12-23T23:53:24Z bdc185fa2f8e084079b0a0fb7189a03a8a4bd788 Compare statement boundaries with all 712580 independent rustc answers
2026-12-23T23:58:02Z proj6, proj-book6, proj-read6. 35/35 accepted + 127/127 Book + 220/220 reader projections now. 9490 lines (343+938+8209), zero multiple states, zero conditions. 3665 arrows (159+525+2981), every endpoint and every fact ID paired incl grouped releases. Corrected 01,11 and the wording cases in 15. A remaining error at closing braces in 03 and 08: join one row too soon. Comparing every piece against the probes in parallel with integration. Not yet full SVG.
2026-12-23T23:58:02Z Give each stretch one state and distinguish call-local loans from later restrictions
2026-12-23T23:58:02Z 570a714bd76995a5405ea005886cf4e37e56575a Give each stretch one state and distinguish call-local loans from later restrictions
2026-12-24T00:00:03Z 4,486/4,486 in tests project, 48,650 arrows, 121,142 dots, 26,374 headers and 180,064 stretches. First strokes.py against 4,485 with answers. Zero multiple states or conditions. 151,650 solid stretches with probes, 18,698 without, 9,716 waiting. 44,216 stated limits agree, 976 conflicts, 247 unexplained read refusals. 4,330 different point flags incl loop self-moves. No shadow or capture resolution in this initial comparison. Classifying after cutover. See core.artifacts/answers/lines-first.json.
2026-12-24T00:00:03Z Audit every projected line against the available rustc questions
2026-12-24T00:00:03Z 748538e8183b032fc91bb691889a1fdfd6ed6efc Audit every projected line against the available rustc questions
2026-12-24T00:01:10Z Received 17. Staged locally for integration: directories src/facts and src/account moved to RUNDIR/trash/legacy, 61,486 deleted lines in 94 files (incl old unit tests to be ported). Retained graph_lines in src/drawing, now 19 used sentence kinds in the test suite plus raw pointers for 20 of 22 (missing signature and explicit lifetime). Initial cause breakdown coming, no repair rounds done yet.
2026-12-24T00:02:14Z Point comparison provisional cause groups in questions/programs. Only the explicit previous iteration diagnostic is settled as probe-caused. 1870/1870 replies reproduced with labels. 1583 10,assignment across dereference 22/7,capture projection treated as local 402/58,conflict on stored reference 30/4,first assignment inside loop or join 49/17,guard binding treated as ordinary local 21/10,invalidation overstates restriction 212/52,probe moved itself in loop 811/240,unresolved binding identity 25/11,unresolved field or binding identity 9/2,write through union 2/1,
2026-12-24T00:10:25Z Draw the Book from checker tables and delete facts and account (65,270 lines removed)
2026-12-24T00:10:26Z b7e68eeddc170f02fffe5d6ea930a900fe29e0a5 Draw the Book from checker tables and delete facts and account (65,270 lines removed)
2026-12-24T00:11:14Z Milestone 1. Counting scripts all run in core.artifacts/cutover-counts.txt. 17,729 lines excluding tests (standalone crate 608 more incl tests), checker 2731, drawing 2341 incl graph lines. Old foundation 0. Patterns 2 holders, 0 ends, 10 drop, 7 point, 41 walks. Old reasoning count now scans no files.
2026-12-24T00:14:37Z Note 20 received. b7e68eed was already committed as the first checkpoint. Comparing rv1 with saved 4e69977a on Book now, restoring r|*r and maintaining the look. First release-draw 13,929 reported ok including 7 too large (format mismatch, 13,922 actual), 85 with assembly notes. Confirmed 2 slow twice, 2 invalid XML tokens, 1 program with unpaired async moves, and same 10 plain rustc failures. Rerun all 15 same before diagnosis.
2026-12-24T00:15:23Z survey2 Capture mutability and loan_killed_at in reaching history. Repair round 1 of point questions. 772->312 outside explicit probe errors (more than halved). Conflict on stored reference worse by 18. Classifications still provisional. 634264 agree, 1123 disagreements 10 cause groups (incl probe). assignment across dereference 22/7, capture projection treated as local 57/17, conflict on stored reference 48/10, first assignment inside loop or join 49/17, guard binding treated as ordinary local 21/10, invalidation overstates restriction 79/28, probe moved itself in loop 811/240, unresolved binding identity 25/11, unresolved field or binding identity 9/2, write through union 2/1
2026-12-24T00:15:23Z Read upvar mutability and loan kills from rustc (312 point gaps outside self-moves)
2026-12-24T00:15:23Z 4753dc1684579a9998a2dac42047c55c25b6a5d7 Read upvar mutability and loan kills from rustc (312 point gaps outside self-moves)
2026-12-24T00:16:20Z Received 21. Stopped comparison, no before/after Book pics. Building §11 structural check.
2026-12-24T00:19:17Z structure1 structure on 4486 programs {} 1 to 6 48237,0,7985,31419,0,34692 cases/programs 1.operand 712/281, 1.parameter 8397/2919, 1.result 39128/4198, 3.orphan-dot 7985/2240, 4.after-last-use 31419/2392, 6.no-sign 34692/4059
2026-12-24T00:19:27Z Count transfers, endpoints, dots, reference liveness, line coverage and signs independently
2026-12-24T00:19:27Z 65636d42c112fc2f22e8491ce7963ed580bd56fb Count transfers, endpoints, dots, reference liveness, line coverage and signs independently
2026-12-24T00:29:17Z structure2 structure on 4486 programs {'unknown': 305} 1 to 6 22767,441,6304,129,0,22477 cases/programs 1.result 22767/3521, 2.missing-end 441/305, 3.orphan-dot 6304/1915, 4.after-last-use 129/71, 6.no-sign 22477/3445
2026-12-24T00:30:47Z structure3 structure on 4486 programs {} 1 to 6 2,0,6631,130,0,24005 cases/programs 1.operand 2/2, 3.orphan-dot 6631/1986, 4.after-last-use 130/72, 6.no-sign 24005/3578
2026-12-24T00:30:48Z Structure2 had 305 rejected pages on an intermediate build. Explicit endpoint failure, including discarded anonymous values. Structure3 separates each arrow from the source dot before hiding and counts hidden arrows by their rule. Checks now enumerate all non-unit results and borrows even for unnamed values, compare after hide. The counts for unused call results included generated macro helpers before.
2026-12-24T00:31:20Z Supply facts to the words crate, make passage ends and stretch states mandatory and check before hiding
2026-12-24T00:31:20Z e4f9109c033f7d8519b35d9951bdc4c9986f7844 Supply facts to the words crate, make passage ends and stretch states mandatory and check before hiding
2026-12-24T00:32:52Z The real page tests require a dot where lines part or meet (page/shape.rs fork-without-dot). My dot count included all those as orphans; adding them as transitions with actual incident edges and keeping the raw count too. Reference parameters are passed but timeline_panel.rs refuses to draw their L. Section 11 calls for it, so restoring it like every other argument. Open wording question: calls with no visible operands at all such as noop() -> (), and fail() -> ! have no transfer to name. Counting them separately from calls that only involve single-use or desugared storage.
2026-12-24T00:34:57Z Applying the six strict patches verbatim only to RUNDIR/strict, so scripts/truth in the worktree stays unchanged (00-task.md). XML control characters verified on both failing programs; both panels parse. New independent test for the compiler Index operand.
2026-12-24T00:40:31Z structure4 {'calls.hidden': 22564, 'calls.signed': 34120, 'junctions': 6703, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 6 0,0,0,0,0,0 cases/programs 
2026-12-24T00:41:06Z Account for junctions, argument arrows, reference liveness and MIR index reads in the drawing
2026-12-24T00:41:06Z 3e8fca204e5f133e58970fcfb186923d5f0ca86d Account for junctions, argument arrows, reference liveness and MIR index reads in the drawing
ROUND PLEASE 3e8fca204e5f133e58970fcfb186923d5f0ca86d
2026-12-24T00:41:06Z First request for whole round to find remaining entry-point and contract issues in parallel. 4,706 actual pages with both panels parsing; before SVG independent check. Plan to replace frame text producers and finish typed IDs, coverage, line, borrow, and saved-variable semantics. Not ready for readers yet.
2026-12-24T00:43:35Z pages1 blind-first {'confirmed': [30, 21], 'contradicted': [11603, 340], 'undecided': [34, 27]} unread {} 5 groups (cases/programs) arrow/confirmed 15/14, holder/undecided 28/25, kind/undecided 6/2, until/confirmed 14/7, whole/confirmed 1/1 of 11667 proven mutations in 347 programs. No program unmeasured. All 4706 underway.
2026-12-24T00:45:18Z Measure strict borrow and arrow checks on real pages without modifying the judge
2026-12-24T00:45:18Z 00b658996b50501635e41ef359cdf8e5fe4b21cd Measure strict borrow and arrow checks on real pages without modifying the judge
2026-12-24T00:52:42Z Round 3e8fca20: 49/49 rv3_issues, shapes pass. Failures (suite counts from logs, overlapping tests): learner 1293/819 programs under test, Book 410/127, regressions 443/569, fixture_facts 259/1005; pages 93240 new, 4 gone with only 60 examples logged. Not 93240 confirmed errors. Across the rest: old vocabulary, old refusal sets, checker reading old identities, genuine missing field columns, code color and scope ticks, macro/async behavior, Clippy 10 (7 unnormalized field types, 2 Freeze calls, 1 unordered debug projection map). Received 24. Adding field ownership and checking actual SVG. Strict mutation run of 4706 at 11 min: 4681 unique fact dumps, progressing through the large tests, 2 job directories left (shapes/cr_p27_big and the expanding Nest<T> test). Other Steve builds are queued.
2026-12-24T00:56:55Z Strict check waiting on the isolated test no_crash/type_ever_larger.rs: the exact q.rs in RUNDIR/tmp/blind-3kf0zmid/ asks if a mutable borrow and a later use of the recursively expanding Nest type conflict. The query has stood since 00:44. No timeout inside the supplied judge. P27 still working through batches. If there is host process visibility can the coordinator tell whether the one child rustc compiling that one q.rs is making progress? No changes to the verdicts or judge. I am continuing with the code while Steve is occupied.
2026-12-24T01:01:27Z The P27 job has finished. Only RUNDIR/tmp/blind-3kf0zmid/q.rs is left. Looks like the individual compiler process for that metadata probe on the expanding Nest<T> has hung (17+ minutes). Host assistance to stop that one child rustc, if confirmed, would unblock the Steve queue while preserving the other 4705 inputs. The execution sandbox of each command doesn't see processes of earlier commands. I'll report this program separately and remeasure with a timeout.
2026-12-24T01:02:10Z survey-strokes1 state 4330 11 groups (cases/programs): different body 421/72, different declaration 496/84, different row Code 104/43, different row ScopeEnd 231/76, different row Silent 2/1, no marker binding 323/30, on the way into a join 929/246, probe moved itself in loop 771/238, same row Code 45/19, same row ScopeEnd 714/195, shared with point check 294/77
survey-strokes1 unexplained-read 247 10 groups (cases/programs): different body 8/4, different declaration 18/10, different row Code 4/4, different row ScopeEnd 42/26, no marker binding 30/11, on the way into a join 2/2, same row Code 1/1, same row ScopeEnd 113/88, shared with point check 10/4, words disagree with chosen point 19/15
survey-strokes1 word 976 11 groups (cases/programs): different body 226/60, different declaration 209/61, different row Code 40/20, different row ScopeEnd 18/13, different row Silent 2/1, no marker binding 49/15, on the way into a join 349/198, same row Code 14/8, same row ScopeEnd 47/27, shared with point check 14/3, words disagree with chosen point 8/4
2026-12-24T01:04:11Z pages1 blind-all {'confirmed': [854, 390], 'contradicted': [216428, 4437], 'undecided': [437, 169]} unread {} 11 groups (cases/programs) argument/confirmed 29/14, arrow/confirmed 276/178, arrow/undecided 8/5, call/confirmed 32/12, holder/confirmed 207/68, holder/undecided 328/130, kind/confirmed 18/6, kind/undecided 66/23, until/confirmed 204/104, until/undecided 35/15, whole/confirmed 88/34
2026-12-24T01:04:13Z pages1 truth-all {'confirmed': [393067, 4652], 'contradicted': [12589, 2910], 'undecided': [11023, 1615]} unread {'unread/': [360, 217]} 23 groups (cases/programs) act 1127/665, arrow 104/46, condition 49/17, dest 266/79, drop 78/65, ended 171/110, holder 844/168, how 20/10, kept 462/154, left out 27/23, mode 791/616, one end 1048/612, part 532/298, paths 1897/541, place 1542/539, scope 1009/517, state 1622/582, state/limit 1/1, state/mayhave 1/1, state/some 1/1, stretch 201/82, type 396/57, until 400/144
2026-12-24T01:05:23Z structure5 {'calls.hidden': 22564, 'calls.signed': 34120, 'junctions': 15506, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T01:05:30Z structure5 state 3690 11 groups (cases/programs): different body 398/68, different declaration 471/79, different row Code 95/41, different row ScopeEnd 202/71, different row Silent 2/1, no marker binding 360/30, on the way into a join 484/168, probe moved itself in loop 800/245, same row Code 45/19, same row ScopeEnd 771/195, shared with point check 62/22
structure5 unexplained-read 401 10 groups (cases/programs): different body 3/3, different declaration 17/9, different row Code 4/4, different row ScopeEnd 24/19, no marker binding 34/12, on the way into a join 191/144, same row Code 1/1, same row ScopeEnd 125/91, shared with point check 1/1, words disagree with chosen point 1/1
structure5 word 648 11 groups (cases/programs): different body 216/56, different declaration 210/61, different row Code 38/18, different row ScopeEnd 18/13, different row Silent 2/1, no marker binding 53/15, on the way into a join 28/20, same row Code 14/8, same row ScopeEnd 46/27, shared with point check 15/4, words disagree with chosen point 8/4
pages2 SVGs 4706 3 issue groups (cases/programs) extra-arrow 1437/910, lost-arrow 247/182, wrong-lane 2022/952
2026-12-24T01:08:46Z The single stuck child rustc killed on type_ever_larger supplied no evidence. Its first blind result must be excluded. Subsequent runs use a 60 s limit per question and report the program as not asked on timeout. First run omitted 53 (52 list/scalar error at UntilDrop, fixed in adapter, 1 type_names_itself rejected by the independent rustc driver).
2026-12-24T01:08:46Z First line repair round, +1177 word agreements, -328 conflicts but +154 refused reads with no explanation, mostly at joins. The second must address what defines a place of insertion or trigger the rethink. First finished SVG audit above (4706). Wrong lane includes waiting brushes whose style lost its wait bit. During layout returns with no named column were invented separately and the renderer kept only one of several arrows to the caller.
2026-12-24T01:08:46Z Place field events on distinct columns and explain Copy independently of destruction
2026-12-24T01:08:46Z 92796838a91da72f8e7ae777d8f306dd10eb1a29 Place field events on distinct columns and explain Copy independently of destruction
2026-12-24T01:12:04Z structure6 {'calls.hidden': 22564, 'calls.signed': 34120, 'junctions': 15506, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T01:13:34Z pages3 SVGs 4706 1 issue groups (cases/programs) lost-arrow 23/14
2026-12-24T01:16:46Z pages3sm2 SVGs 166 1 issue groups (cases/programs) lost-arrow 5/2
2026-12-24T01:18:25Z 29 read. Route pricing experiment set aside under route0. The loop arrows on coincident ends are in verification. Next establish the exact marker binding and insertion cut on the unmodified graph, then check arm joins and exits.
2026-12-24T01:19:58Z pages4 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T01:20:21Z Carry return expressions and moves to the same place through SVG routing
2026-12-24T01:20:21Z 881c9db90f06a497d18aabd2905a674e520a01dd Carry return expressions and moves to the same place through SVG routing
2026-12-24T01:22:20Z original7 {'calls.hidden': 22564, 'calls.signed': 34120, 'junctions': 15506, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T01:24:11Z original7 raw 3 groups (cases/programs) state 3690/780, unexplained-read 401/264, word 648/209
original7 exact 3 groups (cases/programs) state 2410/636, unexplained-read 345/243, word 152/78
original7 q 4 groups (cases/programs) matched 144954/4447, no solid line 28024/2760, other binding 649/126, unreachable 4517/849
original7 point 3 groups (cases/programs) bound 145298/4447, different body 1086/146, different declaration 629/118
original7 state 12 groups (cases/programs) after next ScopeEnd 5/2, before previous ScopeEnd 4/1, different body 774/93, different declaration 506/83, one input of join 480/168, other row Code 95/41, other row ScopeEnd 197/69, other row Silent 2/1, point also disagrees 37/17, probe met itself in loop 784/239, same row Code 40/17, same row ScopeEnd 766/193
original7 unexplained-read 10 groups (cases/programs) after next ScopeEnd 1/1, before previous ScopeEnd 1/1, different body 37/15, different declaration 19/11, one input of join 190/144, other row Code 4/4, other row ScopeEnd 23/18, same row Code 1/1, same row ScopeEnd 124/90, word disagrees with chosen instruction 1/1
original7 word 9 groups (cases/programs) different body 269/71, different declaration 227/64, one input of join 28/20, other row Code 38/18, other row ScopeEnd 18/13, other row Silent 2/1, same row Code 13/7, same row ScopeEnd 45/26, word disagrees with chosen instruction 8/4
2026-12-24T01:36:32Z Development of the question probes. Counts are failed compilations/programs by first error (no drawings or answers omitted from subsequent runs).
anchors1 734 failures, 12 first causes error[E0434] 2/2, error[E0506] 51/51, error[E0502] 431/431, error[E0505] 103/103, error[E0503] 20/20, error[E0499] 96/96, error[E0597] 2/2, error[E0382] 12/12, error[E0501] 5/5, error[E0524] 1/1, error 10/10, error[E0283] 1/1
anchors2 3 failures, 2 first causes error[E0434] 2/2, error 1/1
anchors3 0 failures, 0 first causes 
anchors1 looked up all names in the call copy. This adds uses and can extend a lifetime. anchors2 stops the name copy before type checking, anchors3 also quotes raw identifiers and records lexically illegal captures separately. E0434 11 lookups in 2 programs.
2026-12-24T01:37:01Z structure8 {'calls.hidden': 22564, 'calls.signed': 34120, 'junctions': 15617, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T01:37:04Z structure8 raw 3 groups (cases/programs) state 2163/423, unexplained-read 65/35, word 511/142
structure8 exact 3 groups (cases/programs) state 883/267, unexplained-read 9/9, word 15/10
structure8 q 4 groups (cases/programs) matched 145716/4447, no solid line 27265/2679, other binding 646/126, unreachable 4517/849
structure8 point 3 groups (cases/programs) bound 145983/4447, different body 1086/146, different declaration 629/118
structure8 state 9 groups (cases/programs) different body 774/93, different declaration 506/83, one input of join 3/1, other row Code 10/5, other row ScopeEnd 5/2, other row Silent 9/4, point also disagrees 38/17, probe met itself in loop 793/239, same row ScopeEnd 25/11
structure8 unexplained-read 6 groups (cases/programs) different body 37/15, different declaration 19/11, one input of join 1/1, other row Code 1/1, other row Silent 4/4, same row ScopeEnd 3/3
structure8 word 6 groups (cases/programs) different body 269/71, different declaration 227/64, other row Code 4/3, other row ScopeEnd 1/1, same row ScopeEnd 3/3, word disagrees with chosen instruction 7/3
2026-12-24T01:37:14Z original7 to structure8 disposition (cases/programs) state agrees 1545/430, state newly found 24/15, state no solid line 6/3, state persists 859/265, unexplained-read newly found 4/4, unexplained-read no conflict 340/238, unexplained-read persists 5/5, word newly found 2/2, word no conflict 137/68, word no solid line 2/2, word persists 13/8
2026-12-24T01:37:26Z Lines round 2. Raw 976+247 -> 648+401 -> 511+65=576 (< half of 1223), including the same 496+56 other bindings. Same body, same binding 152+345 -> 15+9=24. Of 497, 477 no conflict, 18 persist, 2 lost solid line. Six newly found. Locations with a question and line 144954 -> 145716. State mismatches on comparable lines 2410 (784 previous iteration) -> 883 (793 previous iteration), leaving 90. One general change: carry lexical insertion points from HIR and MIR through the projection, taking rustc's joined state between statements.
2026-12-24T01:39:08Z pages5 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T01:40:23Z 110 unit tests pass, 3 ignored. New proof first selected both stretches ending at the same instruction, failing once. Now verifies the two by source interval, inside arm and after join.
2026-12-24T01:40:23Z Locate sentence boundaries in HIR and use the compiler point for both line and words
2026-12-24T01:40:23Z 8ca6e12f80530a0cf8c51d4bcfbdc93ca72e521e Locate sentence boundaries in HIR and use the compiler point for both line and words
2026-12-24T01:41:56Z pages5 truth-all {'confirmed': [436954, 4704], 'contradicted': [12861, 2872], 'undecided': [15553, 2310]} unread {'unread/': [376, 220]} 21 groups (cases/programs) act 1143/673, arrow 117/51, condition 98/31, dest 274/80, drop 79/66, ended 207/122, holder 859/174, how 19/9, kept 359/136, left out 16/12, mode 791/619, one end 1209/669, part 527/298, paths 1760/549, place 1866/581, scope 735/385, state 1790/640, state/partly 1/1, stretch 167/46, type 412/59, until 432/153
2026-12-24T01:42:25Z Direct probes for 7 word conflicts in 3 programs. 42 compiles. At all 7 read r and *r accepted, mut r and *r refused E0502, assign r accepted and *r refused E0506. One cause, reborrow holds the referent, not the pointer. See answers/through.json. Starting blind measurement on pages5 (8 cores, 60s cap per question).
2026-12-24T01:45:27Z structure8 24 matched conflicts, 5 causes (cases/programs) silent instruction before join 4/4, loan named the binding in place of the referent 7/3, no entry for next statement 4/3, no exit at end of block 6/6, exit follows different arm 3/3
2026-12-24T01:48:27Z QUESTIONS #30. Some MIR places are not writable as a source expression (anonymous payload of a downcast, compiler temporary). Current words say e.g. the value inside Some or the temporary on L5. I am counting these explicitly. For a back arrow when the holder continues to be used, kind 13 cannot honestly say the holder is unused, so the general ending names just the borrowed place (case cell to row in c1/matrix_double_all). Shall the last form of 13 name the holder without asserting last use?
2026-12-24T01:48:27Z Account for the 24 line conflicts and ask rustc separately about binding and referent
2026-12-24T01:48:27Z f7e16ee1e61b3ba302baf4365d0b1968a5e96552 Account for the 24 line conflicts and ask rustc separately about binding and referent
2026-12-24T01:51:51Z 32 read. No wording changed. Back-arrow check will keep raw and identify reasonless endings separately with both ends and an exact real exit. Clarification on matrix_double_all, same cell name is used in the next iteration which binds a fresh value. Verifying loan versus iterator. Blind check 8 cores, 9 minutes elapsed, only one program still in progress. The empty temporary folder for each repeated judge call is changing every minute. It is progressing. This Steve session queues even a second eight-core measurement; working on independent instrumentation until then.
2026-12-24T01:52:34Z HELP with observing one straggler if still active when you read this. Blind pages5 holds the Steve session since 01:42:26 with 8 cores. Only one blind folder left since 01:49 (blind-m2oklyg1). No q.rs this time. One empty truth folder lasted 77s then changed at 01:51:07. Can you see the file it is on? Please do not kill it while progressing. I can continue with other work, and there is a 30 minute cap on the whole batch.
2026-12-24T02:00:49Z pages5 blind-all {'confirmed': [1140, 523], 'contradicted': [234290, 4500], 'undecided': [451, 175]} unread {} 11 groups (cases/programs) argument/confirmed 34/14, arrow/confirmed 266/171, arrow/undecided 20/15, call/confirmed 32/12, holder/confirmed 226/75, holder/undecided 310/122, kind/confirmed 18/6, kind/undecided 67/24, until/confirmed 475/245, until/undecided 54/26, whole/confirmed 89/34
2026-12-24T02:00:59Z pages5 borrow places on 4706 programs 1632 claim conflicts in 371 programs 5 groups (cases/programs) claim Borrowed longer projection 467/91, claim Borrowed shorter projection 1150/297, claim Reserved shorter projection 15/8, fact longer projection 467/91, fact shorter projection 1165/301
2026-12-24T02:01:18Z Blind finished in 18m. No program timeout. All 4705 measurable programs finished. type_names_itself not measured, as before. Miss rate 0.6 to 0.7 percent with 235881 changed claims. 234290 rejected, 1140 confirmed, 451 undecided. HELP resolved. Added per-program recording and 120s CPU budget for subsequent measurements. Strict decision tracing reproduced all 57 verdicts on first 12 programs. 1632 claims failed new independent BorrowSet projection property.
2026-12-24T02:02:01Z Match rendered loan places to rustc and record the independent blind measurement
2026-12-24T02:02:01Z 778cea15337250505fc8b2302fb36bfa440f76ce Match rendered loan places to rustc and record the independent blind measurement
2026-12-24T02:02:39Z pages6 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T02:02:44Z pages6 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7417/2267, compiler end 26868/2753, end occurrences 27286/2756, exit 418/76, marks 23007/2756, reasonless 739/397
2026-12-24T02:02:49Z #32 matrix_double_all. Actual cell>row@L7:arrow:mutable_die, condition After the last pass. Its release key 9 is loan 4 on [bb33,0] to [bb35,0]. Before true, after false, no survivor, no join. Same exact nonimaginary LoanEnd in independent rustc_events. This exit is correct. Remaining question: at the release the live holders are unnamed MIR locals 33,35. The last named alias cell is local 40. Testing that name separately.
2026-12-24T02:02:50Z pages6 1361 programs, 5 kinds of named temporary (marks/programs) multiple uses Temporary 8101/1006, single use Temporary 130/70, use and destruction Temporary 3520/361, multiple uses Generated 1040/66, use and destruction Generated 4/1
2026-12-24T02:03:16Z #32. Here are three complete programs from the named temporary audit. 130 marks in 70 programs name a one-use temporary. These are still product errors. Multiple uses or use and destruction include the following cases. How to tell the long-lived ones?
multiple uses Temporary inline__scope_conditions_fields_after_matching_a_borrow_of_the_owner hdr:(temporary) the temporary on L2 Declared reads and drops [2, 0]
```rs
fn held(o: Option<String>) -> usize {
    let Some(s) = &o else { return 0; };
    s.len()
}
```
use and destruction Temporary inline__temporary_intervals_array_is_borrowed_through_the_unsizing_coercion hdr:(temporary) the temporary on L2 Declared reads and drops [1, 1]
```rs
fn run(a: String, b: String) -> usize {
    [a, b].len()
}
fn main() {}
```
multiple uses Generated book__c15_03_ref_deref hdr:left_val the temporary on L4 Declared reads and drops [2, 0]
```rs
fn main() {
    let x = 5;
    let y = &x;
    assert_eq!(5, x);
    assert_eq!(5, *y);
}
```
Strict same-verdict instrumentation first full attempt stopped at a path spelling (book/... in TSV versus book__... in the page files). Fixed path key and running again without filtering any rows.
2026-12-24T02:04:28Z pages5 all [12861, 2872] 0 groups (cases/programs) 
pages5 measurement [1758, 858] 4 groups (cases/programs) read and write on one mark 833/530, kind 13 names no unused holder 696/377, compiler raw pointer type 225/17, different declaration 4/3
pages5 review [11103, 2571] 17 groups (cases/programs) release of a loan 2492/682, placement of scope exit 1470/615, origin and destination of a borrow 1346/365, operand classified as read 938/726, destruction and remaining value 824/459, name of the loan place 778/174, target and holders of a loan 698/332, destination of an operand 664/170, passage endpoints 630/346, state at geometric junction 541/295, state at insertion on line 424/227, state when a parameter arrives 209/125, duration of a loan 43/13, move building 25/12, branch condition 13/10, reason changes 5/5, move result 3/1
2026-12-24T02:04:53Z pages5 all [12861, 2872] 0 groups (cases/programs) 
pages5 measurement [2171, 973] 5 groups (cases/programs) read and write on one mark 833/530, kind 13 names no unused holder 696/377, no longer live at entry of arm 413/143, compiler raw pointer type 225/17, different declaration 4/3
pages5 review [10690, 2537] 17 groups (cases/programs) release of a loan 2079/594, placement of scope exit 1470/615, origin and destination of a borrow 1346/365, operand classified as read 938/726, destruction and remaining value 824/459, name of the loan place 778/174, target and holders of a loan 698/332, destination of an operand 664/170, passage endpoints 630/346, state at geometric junction 541/295, state at insertion on line 424/227, state when a parameter arrives 209/125, duration of a loan 43/13, move building 25/12, branch condition 13/10, reason changes 5/5, move result 3/1
2026-12-24T02:05:05Z Raw trace reproduced all 12861 contradictory marks in all 2872 programs with zero differences in form, cause, or verdict. First matched denominator 10690 with 2171 apart by evidence above. Largest review group is loan release (2079), followed by scope exit (1470) and borrow routing (1346). Investigating release first. No change to a judge rule.
2026-12-24T02:06:40Z pages6 truth-sample {'confirmed': [1472, 3], 'contradicted': [15, 2], 'undecided': [29, 2]} unread {'unread/': [19, 1]} 8 groups (cases/programs) act 1/1, arrow 1/1, kept 2/1, paths 1/1, place 3/2, scope 2/1, state 3/1, until 2/1
2026-12-24T02:06:52Z pages6 blind-sample {'contradicted': [1497, 3]} unread {} 0 groups (cases/programs) 
2026-12-24T02:09:59Z Trace every strict verdict and check the lifetime on both sides of each drawn loan end
2026-12-24T02:09:59Z b122fb34595606a1d119032d1c38f3380b74d885 Trace every strict verdict and check the lifetime on both sides of each drawn loan end
2026-12-24T02:17:14Z pages5 all [12861, 2872] 0 groups (cases/programs) 
pages5 measurement [2171, 973] 5 groups (cases/programs) read and write on one mark 833/530, kind 13 names no unused holder 696/377, no longer live at entry of arm 413/143, compiler raw pointer type 225/17, different declaration 4/3
pages5 review [10690, 2537] 17 groups (cases/programs) release of a loan 2079/594, placement of scope exit 1470/615, origin and destination of a borrow 1346/365, operand classified as read 938/726, destruction and remaining value 824/459, name of the loan place 778/174, target and holders of a loan 698/332, destination of an operand 664/170, passage endpoints 630/346, state at geometric junction 541/295, state at insertion on line 424/227, state when a parameter arrives 209/125, duration of a loan 43/13, move building 25/12, branch condition 13/10, reason changes 5/5, move result 3/1
2026-12-24T02:17:34Z Notes 34,35 received. Both facts checked on the page for all 833/530 read+write contradictions. Every one also has a Copy and Assignment of the same rustc place in the same body on the source line of the mark. 832/529 equal printed+source, one/one explicitly hides L1 (inline__tooltip_nested_exhaustion_hidden_row_and_explicit_break). Tests cover explicit and implicit arm entry and shared exit on the jump, lib 113 pass/3 ignored.
2026-12-24T02:17:34Z Keep the exact entrance edge and jump when placing a loan end or shared exit
2026-12-24T02:17:34Z ad160fc7b46290515bebcece6487c15d9a01475d Keep the exact entrance edge and jump when placing a loan end or shared exit
2026-12-24T02:17:59Z layout9 {'calls.hidden': 22564, 'calls.signed': 34120, 'junctions': 15875, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T02:21:11Z pages7 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T02:21:16Z pages7 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7389/2267, compiler end 26865/2753, end occurrences 27283/2756, exit 418/76, marks 22848/2756, reasonless 740/397
2026-12-24T02:21:53Z structure9 {'calls.hidden': 22564, 'calls.signed': 34120, 'junctions': 15875, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T02:21:59Z pages7 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T02:22:03Z pages7 1361 programs, 5 kinds of named temporary (marks/programs) multiple uses Temporary 8083/1006, single use Temporary 130/70, use and destruction Temporary 3518/361, multiple uses Generated 1040/66, use and destruction Generated 4/1
2026-12-24T02:22:36Z Use the loan's own place for the holder list, restriction and last row
2026-12-24T02:22:37Z 119282fd18a311da2dc2d721491be9600220dd90 Use the loan's own place for the holder list, restriction and last row
2026-12-24T02:23:17Z structure9 raw 3 groups (cases/programs) state 2163/423, unexplained-read 65/35, word 511/142
structure9 exact 3 groups (cases/programs) state 883/267, unexplained-read 9/9, word 15/10
structure9 q 4 groups (cases/programs) matched 145716/4447, no solid line 27265/2679, other binding 646/126, unreachable 4517/849
structure9 point 3 groups (cases/programs) bound 145981/4447, different body 1086/146, different declaration 629/118
structure9 state 9 groups (cases/programs) different body 774/93, different declaration 506/83, one input of join 3/1, other row Code 10/5, other row ScopeEnd 5/2, other row Silent 9/4, point also disagrees 38/17, probe met itself in loop 793/239, same row ScopeEnd 25/11
structure9 unexplained-read 6 groups (cases/programs) different body 37/15, different declaration 19/11, one input of join 1/1, other row Code 1/1, other row Silent 4/4, same row ScopeEnd 3/3
structure9 word 6 groups (cases/programs) different body 269/71, different declaration 227/64, other row Code 4/3, other row ScopeEnd 1/1, same row ScopeEnd 3/3, word disagrees with chosen instruction 7/3
2026-12-24T02:23:19Z structure8 to structure9 disposition (cases/programs) state persists 883/267, unexplained-read persists 9/9, word persists 15/10
2026-12-24T02:23:24Z structure9 questions on named part or referent 1656 (cases/programs) column itself 10472/1720, agree mut 714/241, agree read 714/241, other or unresolved binding 640/107, part 503/170, agree assign 228/91, referent 211/80, no source expression 208/75, no comparison 1/1
2026-12-24T02:23:27Z pages7 truth-all {'confirmed': [439157, 4704], 'contradicted': [10398, 2648], 'undecided': [16178, 2419]} unread {'unread/': [108, 43]} 21 groups (cases/programs) act 1143/673, arrow 116/50, condition 102/31, dest 274/80, drop 145/101, ended 104/67, holder 762/174, how 66/20, kept 344/177, left out 23/14, mode 791/619, one end 1205/667, part 525/298, paths 663/243, place 745/307, scope 436/220, state 1912/685, state/partly 1/1, stretch 167/46, type 416/62, until 458/119
2026-12-24T02:26:26Z structure9 questions on named part or referent 1656 (cases/programs) column itself 10472/1720, agree mut 697/233, agree read 697/233, other or unresolved binding 640/107, part 503/170, agree assign 228/91, referent 211/80, no source expression 208/75, other refusal Mutable mut E0501 17/9, other refusal Mutable read E0501 17/9, no comparison 1/1
2026-12-24T02:27:25Z Probe the place named by each restriction as well as the column
2026-12-24T02:27:25Z efe6a07d5d2588022767b22d28f542e162424509 Probe the place named by each restriction as well as the column
2026-12-24T02:27:47Z pages7 all [10398, 2648] 0 groups (cases/programs) 
pages7 measurement [2141, 951] 5 groups (cases/programs) read and write on one mark 833/530, kind 13 names no unused holder 692/375, no longer live at entry of arm 387/142, compiler raw pointer type 225/17, different declaration 4/3
pages7 review [8257, 2253] 16 groups (cases/programs) release of a loan 1449/411, origin and destination of a borrow 1340/364, operand classified as read 938/726, target and holders of a loan 748/344, destruction and remaining value 676/403, destination of an operand 664/170, passage endpoints 629/345, state at geometric junction 628/357, state at insertion on line 445/236, placement of scope exit 366/208, state when a parameter arrives 209/125, branch condition 89/54, duration of a loan 43/13, move building 25/12, reason changes 5/5, move result 3/1
2026-12-24T02:27:52Z pages7 all [10398, 2648] 0 groups (cases/programs) 
pages7 measurement [2141, 951] 5 groups (cases/programs) read and write on one mark 833/530, kind 13 names no unused holder 692/375, no longer live at entry of arm 387/142, compiler raw pointer type 225/17, different declaration 4/3
pages7 review [8257, 2253] 16 groups (cases/programs) release of a loan 1449/411, origin and destination of a borrow 1340/364, operand classified as read 938/726, target and holders of a loan 748/344, destruction and remaining value 676/403, destination of an operand 664/170, passage endpoints 629/345, state at geometric junction 628/357, state at insertion on line 445/236, placement of scope exit 366/208, state when a parameter arrives 209/125, branch condition 89/54, duration of a loan 43/13, move building 25/12, reason changes 5/5, move result 3/1
2026-12-24T02:27:58Z needed0 unnamed places 4706 files, 2 error groups. Cases/programs drop matched twice 844/418, error column without lifetime 1811/995, error name without lifetime 1936/1046, lifetime hidden 1205/764, named place 2785/1361, old spelling 15600/1361, same type and row 24/23, sole keeper at boundary 5/3, visible place 2660/1310
2026-12-24T02:30:13Z Strict repair 1 with 119282fd. pages7 review printed twice due to replay, ONE change and ONE round. Raw 12861 -> 10398 (undecided 15553 -> 16178 worse). Matched 10690 -> 8257. Released loan 2079 -> 1449, scope 1470 -> 366, loan subject 778 -> 0. Worse: target/holders 698 -> 748, junction 541 -> 628, line state 424 -> 445, branch condition 13 -> 89 (82 drop decisions, e.g. shared cleanup on a jump). First replay added a contradiction to learner/generics_stack_limit L19 (drop of temporary Result on top of conditional drop, originally undecided). Saved all raw results and compared by statement and index. Second replay no differences. Original raw verdict always counted. Two-round target <=5345 on same starting count.
2026-12-24T02:30:13Z #34 #35 before changing visibility: 1811/995 unnamed places with columns without either reason, 1936/1046 named in sentences, same type and line 24/23 among the ones already visible with a reason. One example: chain_writes_1082.rs L24 two Vec<String> with actual drops. Won't number them. Full program:
```rs
fn ch(a: &mut Vec<i32>, b: &mut Vec<i32>) {
    for x in a.iter_mut().chain(b.iter_mut()) {
        *x += 1;
    }
}
fn z(c: &mut Vec<i32>, d: &mut Vec<i32>) {
    for (x, y) in std::iter::zip(c.iter_mut(), d.iter_mut()) {
        *y += *x;
    }
}
fn moved(e: &mut Vec<String>, f: &mut Vec<String>) {
    for x in e.iter_mut().chain(f) {
        *x = String::new();
    }
}
fn main() {
    let mut p = vec![1];
    let mut q = [2, 3];
    for x in p.iter_mut().chain(q.iter_mut()).rev() {
        *x *= 2;
    }
    ch(&mut p, &mut vec![2]);
    z(&mut p, &mut vec![2]);
    moved(&mut vec![String::new()], &mut vec![String::new()]);
}
```
2026-12-24T02:30:13Z Record the first strict repair and check every replay against the original questions
2026-12-24T02:30:13Z c209aab79b7d7528978be70dca41e5e2694a3286 Record the first strict repair and check every replay against the original questions
2026-12-24T02:31:25Z Separate instruction proofs (original raw and matched counts also kept) pages5 all [12861, 2872] 0 groups (cases/programs) 
pages5 measurement [4542, 1651] 10 groups (cases/programs) read and write on one mark 833/530, discriminant and move on one mark 757/594, kind 13 names no unused holder 696/377, direct guard store to the named holder 670/95, untracked reference instruction 551/205, no longer live at entry of arm 413/143, reference made for a guard 338/127, compiler raw pointer type 225/17, judge names predecessor 55/17, different declaration 4/3
pages5 review [8319, 2277] 17 groups (cases/programs) release of a loan 1600/540, placement of scope exit 1470/615, destruction and remaining value 824/459, name of the loan place 778/174, target and holders of a loan 698/332, destination of an operand 664/170, passage endpoints 630/346, state at geometric junction 541/295, state at insertion on line 424/227, origin and destination of a borrow 211/61, state when a parameter arrives 209/125, operand classified as read 181/142, duration of a loan 43/13, move building 25/12, branch condition 13/10, reason changes 5/5, move result 3/1
2026-12-24T02:31:29Z Separate instruction proofs (original raw and matched counts also kept) pages7 all [10398, 2648] 0 groups (cases/programs) 
pages7 measurement [4488, 1647] 10 groups (cases/programs) read and write on one mark 833/530, discriminant and move on one mark 757/594, kind 13 names no unused holder 692/375, direct guard store to the named holder 580/95, untracked reference instruction 551/205, no longer live at entry of arm 387/142, reference made for a guard 338/127, compiler raw pointer type 225/17, judge names predecessor 121/25, different declaration 4/3
pages7 review [5910, 1869] 16 groups (cases/programs) release of a loan 994/342, target and holders of a loan 748/344, destruction and remaining value 676/403, destination of an operand 664/170, passage endpoints 629/345, state at geometric junction 628/357, state at insertion on line 445/236, placement of scope exit 366/208, state when a parameter arrives 209/125, origin and destination of a borrow 205/60, operand classified as read 181/142, branch condition 89/54, duration of a loan 43/13, move building 25/12, reason changes 5/5, move result 3/1
2026-12-24T02:31:58Z Strict 1 extra proofs: 8257 remains original matched. With instruction evidence applied to BOTH pages5 and pages7, 8319 -> 5910, largest 994 release, 748 holders. On pages7 757/594 discriminant AND move both claimed and verified on same source line (not a verdict about its condition), 580/95 guard holders directly stored into exactly named guard local, 338/127 corresponding reference makes, 551/205 Rvalue::Ref present at exact place and mode despite no BorrowIndex, 121/25 judge names predecessor of the exact release edge. No changes to judge. Comparing both series next, original 10690 tripwire stands.
2026-12-24T02:31:58Z Check discriminants, guard holders and untracked reference operations against individual MIR events
2026-12-24T02:31:58Z 729920909f5afebf357cc4565eda3c61b93bdbb3 Check discriminants, guard holders and untracked reference operations against individual MIR events
2026-12-24T02:33:27Z Index unnamed lifetimes by elaborated drops and sole live keepers at statement boundaries
2026-12-24T02:33:27Z 086ad00f96c0dcdea90c3baaec24b391784511c2 Index unnamed lifetimes by elaborated drops and sole live keepers at statement boundaries
2026-12-24T02:36:04Z anon2 {'calls.hidden': 22967, 'calls.signed': 33717, 'junctions': 15633, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T02:41:05Z tn2 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T02:41:09Z tn2 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7358/2264, compiler end 26799/2752, end occurrences 27217/2755, exit 418/76, marks 22841/2755, reasonless 757/400
2026-12-24T02:41:14Z tn2 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T02:41:19Z tn2 unnamed places 4706 files, 1 error groups. Cases/programs drop matched twice 1055/530, error name without lifetime 103/53, lifetime hidden 765/535, named place 1374/682, same type and row 36/33, sole keeper at boundary 234/123, visible place 1289/645
2026-12-24T02:41:24Z Separate instruction proofs (original raw and matched counts also kept) pages5 all [12861, 2872] 0 groups (cases/programs) 
pages5 measurement [4542, 1651] 10 groups (cases/programs) read and write on one mark 833/530, discriminant and move on one mark 757/594, kind 13 names no unused holder 696/377, direct guard store to the named holder 670/95, untracked reference instruction 551/205, no longer live at entry of arm 413/143, reference made for a guard 338/127, compiler raw pointer type 225/17, judge names predecessor 55/17, different declaration 4/3
pages5 review [8319, 2277] 17 groups (cases/programs) release of a loan 1600/540, placement of scope exit 1470/615, destruction and remaining value 824/459, name of the loan place 778/174, target and holders of a loan 698/332, destination of an operand 664/170, passage endpoints 630/346, state at geometric junction 541/295, state at insertion on line 424/227, origin and destination of a borrow 211/61, state when a parameter arrives 209/125, operand classified as read 181/142, duration of a loan 43/13, move building 25/12, branch condition 13/10, reason changes 5/5, move result 3/1
2026-12-24T02:41:31Z Separate instruction proofs (original raw and matched counts also kept) pages7 all [10398, 2648] 0 groups (cases/programs) 
pages7 measurement [4488, 1647] 10 groups (cases/programs) read and write on one mark 833/530, discriminant and move on one mark 757/594, kind 13 names no unused holder 692/375, direct guard store to the named holder 580/95, untracked reference instruction 551/205, no longer live at entry of arm 387/142, reference made for a guard 338/127, compiler raw pointer type 225/17, judge names predecessor 121/25, different declaration 4/3
pages7 review [5910, 1869] 16 groups (cases/programs) release of a loan 994/342, target and holders of a loan 748/344, destruction and remaining value 676/403, destination of an operand 664/170, passage endpoints 629/345, state at geometric junction 628/357, state at insertion on line 445/236, placement of scope exit 366/208, state when a parameter arrives 209/125, origin and destination of a borrow 205/60, operand classified as read 181/142, branch condition 89/54, duration of a loan 43/13, move building 25/12, reason changes 5/5, move result 3/1
2026-12-24T02:42:39Z Separate instruction proofs (original raw and matched counts also kept) pages5 all [12861, 2872] 0 groups (cases/programs) 
pages5 measurement [4542, 1651] 10 groups (cases/programs) read and write on one mark 833/530, discriminant and move on one mark 757/594, kind 13 names no unused holder 696/377, direct guard store to the named holder 670/95, untracked reference instruction 551/205, no longer live at entry of arm 413/143, reference made for a guard 338/127, compiler raw pointer type 225/17, judge names predecessor 55/17, different declaration 4/3
pages5 review [8319, 2277] 17 groups (cases/programs) release of a loan 1600/540, placement of scope exit 1470/615, destruction and remaining value 824/459, name of the loan place 778/174, target and holders of a loan 698/332, destination of an operand 664/170, passage endpoints 630/346, state at geometric junction 541/295, state at insertion on line 424/227, origin and destination of a borrow 211/61, state when a parameter arrives 209/125, operand classified as read 181/142, duration of a loan 43/13, move building 25/12, branch condition 13/10, reason changes 5/5, move result 3/1
2026-12-24T02:42:44Z Separate instruction proofs (original raw and matched counts also kept) pages7 all [10398, 2648] 0 groups (cases/programs) 
pages7 measurement [4488, 1647] 10 groups (cases/programs) read and write on one mark 833/530, discriminant and move on one mark 757/594, kind 13 names no unused holder 692/375, direct guard store to the named holder 580/95, untracked reference instruction 551/205, no longer live at entry of arm 387/142, reference made for a guard 338/127, compiler raw pointer type 225/17, judge names predecessor 121/25, different declaration 4/3
pages7 review [5910, 1869] 16 groups (cases/programs) release of a loan 994/342, target and holders of a loan 748/344, destruction and remaining value 676/403, destination of an operand 664/170, passage endpoints 629/345, state at geometric junction 628/357, state at insertion on line 445/236, placement of scope exit 366/208, state when a parameter arrives 209/125, origin and destination of a borrow 205/60, operand classified as read 181/142, branch condition 89/54, duration of a loan 43/13, move building 25/12, reason changes 5/5, move result 3/1
2026-12-24T02:43:27Z Note 36: strengthened two proofs and reran both. 12861 raw /10690 matched /8319 review -> 10398/8257/5910 unchanged. All 10 exceptions reject false claims. Before 3793/1315 rejected and 0 missed, after 3739/1313 rejected, 0 missed, including pure writes with planted read 86/71. Each time skipped 747 read/write and 2 raw pointer cases without another eligible place. Separate issue: in ALL 4 different-declaration cases the real operand stands earlier than its receiving line (ra L73 -> L77). Checking placement independently.
Round 1 regressions by exact verdict then compiler point, key, row and column. Junction 541 -> 628, 535/290 same, 6/6 gone or changed, 70/52 NEW state on dot where end used to stand, 23/20 old same junction corrected subject. Holder 698 -> 748, 579/283 same, 119/77 gone or changed. NEW 80/56 now junction where end used to stand, 3/2 changed loan and 4/2 changed holders from grouping, old 78/41 same loan corrected subject and 4/4 unchanged state on changed span. Branch condition 13 -> 89, 13/10 same, all 76/47 additions existing joined destruction, now tested with prefix. Details core.artifacts/strict/changes.json.
Temporary change trial tn1 45/45 invalid XML from & type label in group id; fixed by unique owner id, tn2 0/4706. 103/53 words without lifetime, tracing now.
2026-12-24T02:43:53Z Challenge all ten strict exceptions with false claims and trace first-round regressions to marks
2026-12-24T02:43:53Z 9021be30cc578bfdac9ad087e6489d9258618823 Challenge all ten strict exceptions with false claims and trace first-round regressions to marks
2026-12-24T02:53:31Z tn3 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T02:53:37Z tn3 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7330/2264, compiler end 26728/2747, end occurrences 26819/2750, exit 91/27, marks 22741/2750, reasonless 757/400
2026-12-24T02:53:43Z tn3 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T02:53:49Z tn3 unnamed places 4706 files, 1 error groups. Cases/programs drop matched twice 1055/530, error name without lifetime 1/1, lifetime hidden 765/535, named place 1272/640, same type and row 36/33, sole keeper at boundary 234/123, visible place 1289/645
2026-12-24T02:54:04Z Question for #34. tn3: 1936/1046 names and 1811/995 columns without lifetime -> 103/53 and 0 -> 1/1 name, 0 columns. Of 1289 shown, 1055 actual drops confirmed twice and 234 sole keepers. The one problem is an aggregate expression with no named successor or call at all, rustviz-plugin/tests/unused_arm_binding_move_1503.rs:
```
fn on_tuple(o: Option<String>, p: Option<String>) {
    match (&o, &p) {
        (Some(x), _) => {
            drop(o);
        }
        _ => {}
    }
}
```
The loan on p lives from L39 until the edge after the test or the assignment of x on L40. x holds a borrow of o only. The tuple has no column or drop and crosses no statement. The dot can say "This line borrows p immutably." What fills the holder slot on p's line L39-40? I propose the exact written recipient from the span of its store, "p is borrowed immutably by (&o, &p)." Using this in the meantime. The same issue may arise for a sole raw address consumed directly in an expression like *(&raw mut *m) = &b (alias_d_slot_raw.rs L15); there {p} is "This line" as for borrows.
2026-12-24T02:54:37Z anon5 {'calls.hidden': 23012, 'calls.signed': 33672, 'junctions': 15633, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T02:57:27Z tn4 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T02:57:31Z tn4 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7330/2264, compiler end 26725/2746, end occurrences 26816/2749, exit 91/27, marks 22738/2749, reasonless 757/400
2026-12-24T02:57:37Z tn4 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T02:57:42Z tn4 unnamed places 4706 files, 0 error groups. Cases/programs drop matched twice 1055/530, lifetime hidden 765/535, named place 1271/639, same type and row 36/33, sole keeper at boundary 234/123, visible place 1289/645
2026-12-24T02:58:22Z clean1 {'calls.hidden': 23011, 'calls.signed': 33673, 'junctions': 15651, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T02:59:37Z #37 removed trial written expression. tn3 1/1 (p) comes back pending HIR piece rule. tn3 vs pages7 signs in final SVG by MIR point 34001 -> 33553 (119 below each structural count, checking). Losses: 283/80 Lend incl 253 left_val and 29 old temporary labels on projected places; 271/202 temporary results; generated lend 7/2 and result 2/2; temporary lend 1/1. Gains: temporary result 110/65, other result 2/2 and lend 4/4. Detailed data core.artifacts/structure/signs-temporary.json. This line below includes named recipients obscured by lowering still being traced.
tn3 This line, marks/programs {'all': [403, 188], 'borrow Shared': [291, 152], 'borrow Mutable': [66, 34], 'reborrow Shared': [31, 22], 'reborrow Mutable': [14, 7], 'raw pointer': [1, 1]}
all pointer_arguments_identical_invocations_have_distinct_positions.rs a@L2:dot:borrow+return 
```rust
fn compare(a:i32,b:i32) {
    let _ = (std::ptr::eq(&a, &b), std::ptr::eq(&a, &b));
}

```
borrow Mutable refs_vec_mut.rs x@L4:dot:borrow 
```rust
fn main() {
    let mut x = 1;
    let mut y = 2;
    let slots = vec![&mut x, &mut y];
    println!("{:?}", slots);
    x += 1;
    println!("{} {}", x, y);
}

```
raw pointer alias_d_slot_raw.rs m@L15:dot:return+use 
```rust
fn store_second<'a>(_: &mut &'a i32, second: &mut &'a &'a i32, src: &'a &'a i32) {
    *second = src;
}

fn main() {
    let a = 1;
    let b = 2;
    let init = &a;
    let q = &b;
    let mut first = &a;
    let mut second = &init;
    let m = &mut first;
    store_second(m, &mut second, &q);
    unsafe {
        *(&raw mut *m) = &b; }
    assert!(std::ptr::eq(first, &a));
    assert!(std::ptr::eq(second, &q));
}

```
2026-12-24T02:59:37Z Keep unnamed places for real drops and live origins, and follow compiler reads inside expansions
2026-12-24T02:59:37Z 576e5f769464435cabb4d4751c2e0fdeebe0001a Keep unnamed places for real drops and live origins, and follow compiler reads inside expansions
2026-12-24T03:02:59Z drops1 cleanup occurrences on 4706 programs 1 error groups. Cases/programs occurrences 17664/4106, confirmed by second compiler dump 13329/3934, exit Always 1511/672, field 650/256, exit Never 595/290, on parent 282/184, destructor call 219/119, Sometimes to Always 195/130, exit Sometimes 119/61, Sometimes to Never 104/83, check block remapping 45/33, error entrance disagrees 5/5
2026-12-24T03:03:04Z drops1 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T03:03:09Z drops1 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7330/2264, compiler end 26725/2746, end occurrences 26816/2749, exit 91/27, marks 22738/2749, reasonless 757/400
2026-12-24T03:06:29Z drops2 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T03:06:34Z drops2 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7330/2264, compiler end 26725/2746, end occurrences 26816/2749, exit 91/27, marks 22738/2749, reasonless 757/400
2026-12-24T03:06:39Z drops2 cleanup occurrences on 4706 programs 0 error groups. Cases/programs occurrences 17664/4106, confirmed by second compiler dump 13329/3934, exit Always 1480/667, field 650/256, exit Never 595/290, on parent 282/184, confirmed destructor call 210/115, exit Sometimes 150/81, Sometimes to Always 111/76, Sometimes to Never 104/83, confirmed through lowered pointer 33/24, check block remapping 12/9, check destructor call 9/4
2026-12-24T03:08:56Z Read each drop flag and incoming value on the way into a shared cleanup
2026-12-24T03:08:56Z 309ae086da913d50ad7fc7d86c6937fe6ed16052 Read each drop flag and incoming value on the way into a shared cleanup
2026-12-24T03:11:42Z gaps1 {'calls.hidden': 23010, 'calls.signed': 33674, 'junctions': 15647, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T03:13:36Z gaps2 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T03:13:42Z gaps2 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7330/2264, compiler end 26725/2746, end occurrences 26816/2749, exit 91/27, marks 22738/2749, reasonless 757/400
2026-12-24T03:13:48Z gaps2 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T03:13:54Z gaps2 unnamed places 4706 files, 0 error groups. Cases/programs drop matched twice 1055/530, lifetime hidden 765/535, named place 1271/639, same type and row 36/33, sole keeper at boundary 234/123, visible place 1289/645
2026-12-24T03:14:05Z gaps1 raw 3 groups (cases/programs) state 2165/423, unexplained-read 122/69, word 396/125
gaps1 exact 3 groups (cases/programs) state 883/267, unexplained-read 50/40, word 13/9
gaps1 q 4 groups (cases/programs) matched 145786/4447, no solid line 27191/2672, other binding 650/126, unreachable 4517/849
gaps1 point 3 groups (cases/programs) bound 146051/4447, different body 1090/146, different declaration 629/118
gaps1 state 9 groups (cases/programs) different body 776/93, different declaration 506/83, one input of join 3/1, other row Code 10/5, other row ScopeEnd 5/2, other row Silent 9/4, point also disagrees 38/17, probe met itself in loop 793/239, same row ScopeEnd 25/11
gaps1 unexplained-read 7 groups (cases/programs) different body 53/18, different declaration 19/11, one input of join 1/1, other row Code 1/1, other row Silent 4/4, same row ScopeEnd 3/3, word disagrees with chosen instruction 41/33
gaps1 word 6 groups (cases/programs) different body 156/54, different declaration 227/64, other row Code 2/2, other row ScopeEnd 1/1, same row ScopeEnd 3/3, word disagrees with chosen instruction 7/3
2026-12-24T03:14:07Z structure9 to gaps1 disposition (cases/programs) state persists 883/267, unexplained-read newly found 40/32, unexplained-read persists 9/9, word no conflict 2/1, word persists 13/9
2026-12-24T03:14:12Z gaps1 questions on named part or referent 1650 (cases/programs) column itself 10358/1715, agree mut 694/233, agree read 694/233, part 502/170, other or unresolved binding 481/69, agree assign 228/91, referent 209/80, no source expression 198/74, other refusal Mutable mut E0501 17/9, other refusal Mutable read E0501 17/9, no comparison 1/1
2026-12-24T03:14:18Z gaps2 cleanup occurrences on 4706 programs 0 error groups. Cases/programs occurrences 17683/4106, confirmed by second compiler dump 13345/3934, exit Always 1482/667, field 670/261, exit Never 595/290, on parent 294/189, confirmed destructor call 219/119, exit Sometimes 150/81, Sometimes to Always 111/76, Sometimes to Never 104/83, confirmed through lowered pointer 40/28, check block remapping 8/5
2026-12-24T03:14:55Z gaps2 cleanup occurrences on 4706 programs 1 error groups. Cases/programs occurrences 17683/4106, confirmed by second compiler dump 13345/3934, exit Always 1482/667, field 670/261, exit Never 595/290, on parent 294/189, confirmed destructor call 219/119, exit Sometimes 150/81, Sometimes to Always 111/76, Sometimes to Never 104/83, confirmed through lowered pointer 40/28, confirmed through coroutine field 5/2, error block remapping 3/3
2026-12-24T03:14:58Z gaps2 interior checks cases/programs blank pieces 1007/450, positive span 1007/450, silent-over-statement trials 450/450, silent-state trials 450/450, silent-hover trials 450/450, silent-line trials 450/450 missed 0
2026-12-24T03:18:10Z gaps3 {'calls.hidden': 23010, 'calls.signed': 33674, 'junctions': 15645, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,13 cases/programs 7.unmapped-drop 13/10
2026-12-24T03:18:15Z gaps3 raw 3 groups (cases/programs) state 2165/423, unexplained-read 74/38, word 398/126
gaps3 exact 3 groups (cases/programs) state 883/267, unexplained-read 9/9, word 15/10
gaps3 q 4 groups (cases/programs) matched 145786/4447, no solid line 27191/2672, other binding 650/126, unreachable 4517/849
gaps3 point 3 groups (cases/programs) bound 146051/4447, different body 1090/146, different declaration 629/118
gaps3 state 9 groups (cases/programs) different body 776/93, different declaration 506/83, one input of join 3/1, other row Code 10/5, other row ScopeEnd 5/2, other row Silent 9/4, point also disagrees 38/17, probe met itself in loop 793/239, same row ScopeEnd 25/11
gaps3 unexplained-read 6 groups (cases/programs) different body 46/18, different declaration 19/11, one input of join 1/1, other row Code 1/1, other row Silent 4/4, same row ScopeEnd 3/3
gaps3 word 6 groups (cases/programs) different body 156/54, different declaration 227/64, other row Code 4/3, other row ScopeEnd 1/1, same row ScopeEnd 3/3, word disagrees with chosen instruction 7/3
2026-12-24T03:18:16Z structure9 to gaps3 disposition (cases/programs) state persists 883/267, unexplained-read persists 9/9, word persists 15/10
2026-12-24T03:18:21Z gaps3 questions on named part or referent 1662 (cases/programs) column itself 10471/1720, agree mut 699/233, agree read 699/233, part 505/170, other or unresolved binding 485/70, agree assign 230/91, referent 211/80, no source expression 208/75, other refusal Mutable mut E0501 17/9, other refusal Mutable read E0501 17/9, no comparison 1/1
2026-12-24T03:20:11Z gaps4 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T03:20:17Z gaps4 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7330/2264, compiler end 26725/2746, end occurrences 26816/2749, exit 91/27, marks 22738/2749, reasonless 757/400
2026-12-24T03:20:28Z gaps2 rustc probes inside blank sections, rows/programs refused 605/340, accepted 235/133, accepted, unreachable 80/74
2026-12-24T03:20:34Z gaps4 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T03:21:14Z gaps5 {'calls.hidden': 23010, 'calls.signed': 33674, 'junctions': 15645, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T03:21:21Z gaps4 unnamed places 4706 files, 0 error groups. Cases/programs drop matched twice 1055/530, lifetime hidden 765/535, named place 1271/639, same type and row 36/33, sole keeper at boundary 234/123, visible place 1289/645
2026-12-24T03:21:32Z gaps4 cleanup occurrences on 4706 programs 0 error groups. Cases/programs occurrences 17683/4106, confirmed by second compiler dump 13346/3934, exit Always 1482/667, field 673/264, exit Never 595/290, on parent 294/189, confirmed destructor call 219/119, exit Sometimes 150/81, Sometimes to Always 111/76, Sometimes to Never 104/83, confirmed through lowered pointer 40/28, confirmed through coroutine field 5/2, confirmed through captured field 2/2
2026-12-24T03:21:35Z gaps4 interior checks cases/programs blank pieces 798/352, positive span 798/352, silent-over-statement trials 352/352, silent-state trials 352/352, silent-hover trials 352/352, silent-line trials 352/352 missed 0
2026-12-24T03:21:41Z gaps4 rustc probes inside blank sections, rows/programs refused 581/330, accepted 117/39, accepted, unreachable 3/3
2026-12-24T03:21:50Z All 13 unmapped drops in 10 programs in gaps3 were the return of an opaque type in borrowck and the revealed type in runtime MIR. Normalizing types with rustc resolves 13/10. Of 17683 cleanup claims gaps4 the 13612 positive claims all have an independent instruction, the rest a move history and missing value. Includes two newly correct fields of captures in async (used to say closure instead of path). 125 library tests pass with 3 ignored.
2026-12-24T03:21:50Z Recover the exact drop receiver through Box pointers and coroutine frames
2026-12-24T03:21:50Z 0f23164f0cdb51beaef2717718d59743a37267d5 Recover the exact drop receiver through Box pointers and coroutine frames
2026-12-24T03:22:16Z gaps4 accepted insertion in MIR rows/programs another body 114/36, unclassified body 6/3
2026-12-24T03:22:22Z gaps2 accepted insertion in MIR rows/programs same function 112/89, same function unreachable 73/67, another body 114/36, unclassified body 16/9
2026-12-24T03:22:40Z gaps4 accepted insertion in MIR rows/programs another body 120/39
2026-12-24T03:22:47Z gaps2 accepted insertion in MIR rows/programs same function 118/94, same function unreachable 77/71, another body 120/39
2026-12-24T03:23:37Z gaps3 limits at insertion probes pieces/programs shown 12179/1854, same body 11840/1841, no accepted insertion 284/115, not located 53/26, file not asked 2/1
2026-12-24T03:25:23Z gaps6 {'calls.hidden': 23016, 'calls.signed': 33668, 'junctions': 15645, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T03:25:29Z gaps6 raw 3 groups (cases/programs) state 2165/423, unexplained-read 74/38, word 398/126
gaps6 exact 3 groups (cases/programs) state 883/267, unexplained-read 9/9, word 15/10
gaps6 q 4 groups (cases/programs) matched 145786/4447, no solid line 27191/2672, other binding 650/126, unreachable 4517/849
gaps6 point 3 groups (cases/programs) bound 146051/4447, different body 1090/146, different declaration 629/118
gaps6 state 9 groups (cases/programs) different body 776/93, different declaration 506/83, one input of join 3/1, other row Code 10/5, other row ScopeEnd 5/2, other row Silent 9/4, point also disagrees 38/17, probe met itself in loop 793/239, same row ScopeEnd 25/11
gaps6 unexplained-read 6 groups (cases/programs) different body 46/18, different declaration 19/11, one input of join 1/1, other row Code 1/1, other row Silent 4/4, same row ScopeEnd 3/3
gaps6 word 6 groups (cases/programs) different body 156/54, different declaration 227/64, other row Code 4/3, other row ScopeEnd 1/1, same row ScopeEnd 3/3, word disagrees with chosen instruction 7/3
2026-12-24T03:25:30Z structure9 to gaps6 disposition (cases/programs) state persists 883/267, unexplained-read persists 9/9, word persists 15/10
2026-12-24T03:25:35Z gaps6 questions on named part or referent 1662 (cases/programs) column itself 10471/1720, agree mut 699/233, agree read 699/233, part 505/170, other or unresolved binding 485/70, agree assign 230/91, referent 211/80, no source expression 208/75, other refusal Mutable mut E0501 17/9, other refusal Mutable read E0501 17/9, no comparison 1/1
2026-12-24T03:25:39Z gaps6 limits at insertion probes pieces/programs shown 11895/1842, same body 11840/1841, not located 53/26, file not asked 2/1
#37 first projection with silence relied on unique instruction matches. gaps1 new unexplained reads 40/32, prior raw 576 becomes 518 (122 unexplained,396 words), exact 24 becomes 63. gaps2 accepted insertions on silent pieces 315, 195 were the same function, 120 another body, checked against built MIR. gaps3 keeps HIR lexical slots even when two destinations use the same span. All 40 new unexplained reads gone. gaps4 120 accepted, all in another body (e.g. closure with outer column standing beside it), 581 refused. All 1408 planted errors reported. Still showed 284/115 limits with a failed insertion probe. Cause a tail that produces the result of a block is not followed by a slot for another statement. Use typeck at the tail. gaps6 0/0 such limits, 53/26 not located, 2/1 not asked (type_ever_larger). Exact comparison same 24 as structure9. Rerun by compiling each gap with a fresh marker under way. Visibility cost of the last change 33674 to 33668 signed calls. 6/3 all calls to hidden receivers no longer counted as real values between statements. 4 iter results hidden in the loop of p4_iterator_review and inline/iterator_holders_branch_loop_bypass_a_named_iterator, 2 split_at_mut results in learner/y54, where the two returned parts are given to a and b and these should still have signs. To cover when tracing results through temporary aggregates.
gaps4 on 4706 files 388/174 This line marks still provisional. Borrow shared 287/148 mutable 66/34, reborrow shared 20/12 mutable 14/7, raw address 1/1. 1289 visible temporaries in 645 programs, 1055/530 actual drop and 234/123 sole keeper. No claim about a hidden temporary. 36 marks in 33 programs with same visible type on the same line, no numbering.
2026-12-24T03:26:46Z gaps6 raw claims 472 (74+398) from 576 (65+511), hence unexplained +9, raw state 2163 to 2165 (+2). No change on same body and declaration, and no loss of comparisons there. Hits on actual named part or referent 1662/1662 yes/no, 34 E0501 apart as before.
2026-12-24T03:26:46Z Separate an expression interior from a legal statement gap, with rustc probes
2026-12-24T03:26:46Z 5fada488334251f556be7a3dabf8514a9694f1ae Separate an expression interior from a legal statement gap, with rustc probes
2026-12-24T03:27:25Z gaps7 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T03:27:30Z gaps7 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7321/2264, compiler end 26681/2745, end occurrences 26772/2748, exit 91/27, marks 22697/2748, reasonless 748/398
2026-12-24T03:27:35Z gaps7 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T03:27:41Z gaps7 unnamed places 4706 files, 0 error groups. Cases/programs drop matched twice 1055/530, lifetime hidden 765/535, named place 1137/583, same type and row 33/31, sole keeper at boundary 100/60, visible place 1155/589
2026-12-24T03:27:50Z gaps7 cleanup occurrences on 4706 programs 0 error groups. Cases/programs occurrences 17662/4106, confirmed by second compiler dump 13346/3934, exit Always 1482/667, field 673/264, exit Never 595/290, on parent 294/189, confirmed destructor call 219/119, exit Sometimes 150/81, Sometimes to Always 111/76, Sometimes to Never 104/83, confirmed through lowered pointer 40/28, confirmed through coroutine field 5/2, confirmed through captured field 2/2
2026-12-24T03:27:58Z gaps7 interior checks cases/programs blank pieces 1087/438, positive span 1087/438, silent-over-statement trials 438/438, silent-state trials 438/438, silent-hover trials 438/438, silent-line trials 438/438 missed 0
2026-12-24T03:28:05Z gaps7 rustc probes inside blank sections, rows/programs refused 823/416, accepted 117/39, accepted, unreachable 3/3
2026-12-24T03:28:12Z gaps7 accepted insertion in MIR rows/programs another body 120/39
2026-12-24T03:29:19Z bands0 {'calls.hidden': 23016, 'calls.signed': 33668, 'junctions': 15645, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T03:31:02Z bands1 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T03:31:07Z bands1 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7321/2264, compiler end 26681/2745, end occurrences 26772/2748, exit 91/27, marks 22697/2748, reasonless 748/398
2026-12-24T03:32:54Z gaps4 compiled insertions on 9084 rows with displayed limits, pieces/programs same body 12175/1929, refused 286/117, probe failure 8/2
2026-12-24T03:32:57Z gaps7 compiled insertions on 8844 rows with displayed limits, pieces/programs same body 12175/1929, probe failure 8/2
2026-12-24T03:34:02Z scope0 {'calls.hidden': 23016, 'calls.signed': 33668, 'junctions': 15588, 'calls.no-transfer': 1443} structure on 4486 programs {} 1 to 7 0,0,0,0,0,0,0 cases/programs 
2026-12-24T03:34:07Z bands1 strand geometry 4706 programs, cases/programs sections 9280/2556, error row 2587/616, outlines 7304/2556, damaged 7304/2556, exact target 2881/997, overlap with target 5058/996, divided 1217/779
2026-12-24T03:34:12Z scope0 raw 3 groups (cases/programs) state 2167/427, unexplained-read 72/36, word 402/130
scope0 exact 3 groups (cases/programs) state 884/271, unexplained-read 7/7, word 18/13
scope0 q 4 groups (cases/programs) matched 145895/4447, no solid line 27080/2654, other binding 652/128, unreachable 4517/849
scope0 point 3 groups (cases/programs) bound 146160/4447, different body 1092/148, different declaration 629/118
scope0 state 8 groups (cases/programs) different body 777/94, different declaration 506/83, one input of join 7/3, other row Code 10/5, other row ScopeEnd 11/5, point also disagrees 38/17, probe met itself in loop 793/239, same row ScopeEnd 25/11
scope0 unexplained-read 5 groups (cases/programs) different body 46/18, different declaration 19/11, one input of join 3/3, other row Code 1/1, same row ScopeEnd 3/3
scope0 word 6 groups (cases/programs) different body 157/55, different declaration 227/64, other row Code 4/3, other row ScopeEnd 4/4, same row ScopeEnd 3/3, word disagrees with chosen instruction 7/3
2026-12-24T03:34:14Z structure9 to scope0 disposition (cases/programs) state agrees 12/5, state newly found 13/6, state persists 871/266, unexplained-read newly found 3/3, unexplained-read no conflict 5/5, unexplained-read persists 4/4, word newly found 3/3, word persists 15/10
2026-12-24T03:34:17Z scope0 questions on named part or referent 1662 (cases/programs) column itself 10471/1720, agree mut 699/233, agree read 699/233, part 505/170, other or unresolved binding 485/70, agree assign 230/91, referent 211/80, no source expression 208/75, other refusal Mutable mut E0501 17/9, other refusal Mutable read E0501 17/9, no comparison 1/1
2026-12-24T03:34:20Z scope0 limits at insertion probes pieces/programs shown 11895/1842, same body 11840/1841, not located 53/26, file not asked 2/1
2026-12-24T03:35:55Z bands2 SVGs 4706 0 issue groups (cases/programs) 
2026-12-24T03:35Z #38 Running strict round 2 on bands2 (all current product changes including target changes on reference brackets and the jump destination scope fix) using the frozen #36 proof set. Will replay intermediate sets to attribute changes, and report before proceeding with any repairs.
2026-12-24T03:35:59Z bands2 end witnesses on 4706 files, 0 error groups. Cases/programs back arrows 7321/2264, compiler end 26681/2745, end occurrences 26772/2748, exit 91/27, marks 22697/2748, reasonless 748/398
2026-12-24T03:36:05Z bands2 borrow places on 4706 programs 0 claim conflicts in 0 programs 0 groups (cases/programs) 
2026-12-24T03:36:09Z bands2 unnamed places 4706 files, 0 error groups. Cases/programs drop matched twice 1055/530, lifetime hidden 764/534, named place 1137/583, same type and row 33/31, sole keeper at boundary 100/60, visible place 1155/589
2026-12-24T03:36:18Z bands2 cleanup occurrences on 4706 programs 0 error groups. Cases/programs occurrences 17553/4106, confirmed by second compiler dump 13287/3934, exit Always 1394/633, field 672/264, exit Never 537/263, on parent 289/189, confirmed destructor call 219/119, exit Sometimes 130/69, Sometimes to Always 66/49, Sometimes to Never 66/55, confirmed through lowered pointer 40/28, confirmed through coroutine field 5/2, confirmed through captured field 2/2
2026-12-24T03:36:20Z bands2 interior checks cases/programs blank pieces 1087/438, positive span 1087/438, silent-over-statement trials 438/438, silent-state trials 438/438, silent-hover trials 438/438, silent-line trials 438/438 missed 0
2026-12-24T03:36:26Z bands2 rustc probes inside blank sections, rows/programs refused 823/416, accepted 117/39, accepted, unreachable 3/3
2026-12-24T03:36:33Z bands2 accepted insertion in MIR rows/programs another body 120/39
2026-12-24T03:36:35Z bands2 compiled insertions on 8844 rows with displayed limits, pieces/programs same body 12175/1929, probe failure 8/2
2026-12-24T03:38:18Z bands2 truth-all {'confirmed': [432477, 4705], 'contradicted': [9157, 2314], 'undecided': [11529, 2279]} unread {'unread/': [148, 74]} 21 groups (cases/programs) act 1101/662, arrow 469/246, condition 104/32, dest 661/121, drop 92/73, ended 41/31, holder 724/144, how 66/20, kept 524/189, left out 23/14, mode 505/401, one end 844/445, part 180/113, paths 667/191, place 516/188, scope 124/83, state 1504/577, state/partly 1/1, stretch 145/43, type 408/55, until 458/120
2026-12-24T03:39:34Z bands2 all [9157, 2314] 0 groups (cases/programs) 
bands2 measurement [2164, 962] 5 groups (cases/programs) read and write on one mark 849/540, kind 13 names no unused holder 700/376, no longer live at entry of arm 386/141, compiler raw pointer type 225/17, different declaration 4/3
bands2 review [6993, 1763] 16 groups (cases/programs) release of a loan 1624/420, origin and destination of a borrow 1077/273, destination of an operand 1001/192, operand classified as read 630/495, passage endpoints 613/275, state at geometric junction 570/344, state at insertion on line 398/153, target and holders of a loan 351/185, destruction and remaining value 285/199, state when a parameter arrives 211/127, placement of scope exit 103/82, duration of a loan 43/13, move building 40/29, branch condition 34/26, holder going 8/4, reason changes 5/5
2026-12-24T03:39:38Z Separate instruction proofs (original raw and matched counts also kept) bands2 all [9157, 2314] 0 groups (cases/programs) 
bands2 measurement [3977, 1469] 10 groups (cases/programs) read and write on one mark 849/540, kind 13 names no unused holder 700/376, direct guard store to the named holder 565/92, discriminant and move on one mark 502/398, no longer live at entry of arm 386/141, reference made for a guard 334/125, untracked reference instruction 291/109, compiler raw pointer type 225/17, judge names predecessor 121/25, different declaration 4/3
bands2 review [5180, 1468] 16 groups (cases/programs) release of a loan 1178/353, destination of an operand 1001/192, passage endpoints 613/275, state at geometric junction 570/344, state at insertion on line 398/153, target and holders of a loan 351/185, destruction and remaining value 285/199, origin and destination of a borrow 212/66, state when a parameter arrives 211/127, operand classified as read 128/101, placement of scope exit 103/82, duration of a loan 43/13, move building 40/29, branch condition 34/26, holder going 8/4, reason changes 5/5
2026-12-24T03:39:43Z #36/#38 TRIPWIRE MISSED. Stopped product repairs. Raw 12861 -> 10398 -> 9157, first match 10690 -> 8257 -> 6993, frozen 8319 -> 5910 -> 5180 (1020 over 4160). Strict checked 4705, type_names_itself still not checked. 9157/9157 reproduced. Groups immediately above. Release +184 and operand destination +337 stand out. Building clean snapshots of all five intervening commits to attribute the increases. Writing outbox/rethink.md.
2026-12-24T03:41:11Z #17 RETHINK READY outbox/rethink.md. First diagnosis is the assumption that any instruction supporting a fact also supports putting that fact at its projected source site. Three examples include a generated branch, a spurious boundary and a neighbouring state. Measuring these without changing either count.
2026-12-24T03:43:10Z strict-086ad00f truth-all {'confirmed': [439157, 4704], 'contradicted': [10399, 2648], 'undecided': [16177, 2419]} unread {'unread/': [108, 43]} 21 groups (cases/programs) act 1143/673, arrow 116/50, condition 102/31, dest 274/80, drop 145/101, ended 104/67, holder 762/174, how 66/20, kept 344/177, left out 23/14, mode 791/619, one end 1205/667, part 525/298, paths 664/243, place 745/307, scope 436/220, state 1912/685, state/partly 1/1, stretch 167/46, type 416/62, until 458/119
2026-12-24T03:44:29Z pages7 to bands2 review by site, same identity, changes, additions and retirements in cases/programs. No cases removed from review.
release of a loan all 1178/353, same 988/340, new 190/21, gone 6/4 where arm / different row / no condition 194/107, arm / on row / no condition 176/21, arm / on row / arm 162/46, arm / different row / arm 148/67, all / on row / no condition 131/37, all / on row / arm 104/38, arm / different row / prefix 41/13, all / different row / prefix 33/11, all / on row / arm + arm / on row / arm 33/11, all in macro / on row / no condition 27/6, all / on row / prefix 26/8, all / on row / prefix + arm / on row / prefix 24/6, all / different row / no condition 21/7, arm / on row / prefix 18/7, all in macro / on row / arm 6/2, all / different row / prefix + arm / on row / prefix 6/1, all in macro / on row / prefix 6/1, arm in macro / on row / no condition 5/1, arm / different row / arm + arm / different row / no condition 4/4, all / different row / arm 3/1, all / on row / arm + arm / different row / no condition + arm / on row / arm 3/3, arm / different row / no condition + arm / on row / arm 3/1, all / on row / arm + arm / different row / arm 2/1, all / on row / arm + arm / different row / no condition 1/1, arm / different row / arm + arm / on row / arm 1/1
destination of an operand all 1001/192, new 632/103, same 369/91, gone 295/85 where Drop 550/84, no temporary 355/91, keeper between same-row statements or internal 68/14, caller 24/12, keeper on insertion 4/2
passage endpoints all 613/275, gone 575/325, new 559/256, same 54/32 where Drop 557/254, no temporary 28/14, caller 27/19, keeper on insertion 1/1
state at geometric junction all 570/344, same 432/291, gone 196/74, new 138/62 where Fork / neither gap 176/125, End / prior gap 139/90, Join / neither gap 118/84, End / neither gap 105/60, State / neither gap 23/18, Start / neither gap 9/7
destruction and remaining value gone 427/239, all 285/199, same 249/177, new 36/28 where same row + whole / normal / Always 161/113, same row + whole / normal / Always + whole / normal / Never 34/31, moved from another row + whole / exit / Always 31/25, moved from another row + whole / normal / Always 17/15, part / normal / Always 8/5, same row + whole / normal / Sometimes 7/7, moved from another row + part / exit / Sometimes 5/4, part / exit / Sometimes 4/2, moved from another row + part / exit / Never 4/4, moved from another row + whole / exit / Sometimes 3/3, whole / normal / Always 2/2, part / normal / Sometimes 2/2, moved from another row + part / normal / Sometimes + whole / normal / Always 2/2, part / normal / Sometimes + same row 1/1, whole / normal / Sometimes 1/1, part / exit / Always 1/1, moved from another row + whole / normal / Never 1/1, same row + whole / normal / Always + whole / normal / Sometimes 1/1
target and holders of a loan gone 411/254, all 351/185, same 337/176, new 14/12 where Borrowed 221/130, May 50/39, IsReference 45/22, IsBorrowing 35/20
state at insertion on line all 398/153, same 262/113, gone 183/125, new 136/43 where MayLack 151/47, Holds 131/37, MovedOut 63/49, Restricted 51/21, Reserved 2/1
placement of scope exit gone 280/141, all 103/82, same 86/70, new 17/12 where moved from another row 70/60, moved from another row + whole / normal / Always 13/11, moved from another row + whole / exit / Always 7/7, moved from another row + whole / normal / Never 5/4, moved from another row + part / exit / Never 4/4, moved from another row + whole / exit / Never 2/2, moved from another row + whole / normal / Sometimes 1/1, same row 1/1
origin and destination of a borrow all 212/66, same 167/54, new 45/15, gone 38/10 where no temporary 190/60, keeper between same-row statements or internal 13/7, keeper on insertion 6/2, Drop 3/2
state when a parameter arrives all 211/127, same 207/125, new 4/4, gone 2/2 where Holds 153/102, Passed 56/24, CopiedIntoNew 2/2
operand classified as read all 128/101, same 126/99, gone 55/47, new 2/2 where Reads 128/101
branch condition gone 67/45, all 34/26, same 22/18, new 12/8 where DroppedIfThere 24/18, ItMovedOut 6/5, Moves 2/1, CopiedIntoNew 1/1, MayComeFrom 1/1
duration of a loan all 43/13, same 43/13 where MayComeFrom 43/13
move building all 40/29, new 23/18, same 17/11, gone 8/5 where no temporary 39/28, keeper on insertion 1/1
holder going all 8/4, new 8/4 where BorrowMade 8/4
reason changes all 5/5, same 5/5 where Changes 5/5
move result gone 3/1 where 
2026-12-24T03:44:39Z bands1 to bands2 changes by exit instruction among 4706 programs, cases/programs scope duplicate 234/80, drop other decision 83/34, scope displaced 77/30, drop duplicate 70/44, drop displaced 37/19, scope retained away from source 1/1
2026-12-24T03:44:41Z gaps4 compiled insertions on 9084 rows with displayed limits, pieces/programs same body 12181/1930, refused 286/117, probe failure 2/1
2026-12-24T03:44:44Z gaps7 compiled insertions on 8844 rows with displayed limits, pieces/programs same body 12181/1930, probe failure 2/1
2026-12-24T03:44:46Z bands2 compiled insertions on 8844 rows with displayed limits, pieces/programs same body 12181/1930, probe failure 2/1
2026-12-24T03:44:51Z strict-086ad00f all [10399, 2648] 0 groups (cases/programs) 
strict-086ad00f measurement [2141, 951] 5 groups (cases/programs) read and write on one mark 833/530, kind 13 names no unused holder 692/375, no longer live at entry of arm 387/142, compiler raw pointer type 225/17, different declaration 4/3
strict-086ad00f review [8258, 2253] 16 groups (cases/programs) release of a loan 1449/411, origin and destination of a borrow 1340/364, operand classified as read 938/726, target and holders of a loan 748/344, destruction and remaining value 677/404, destination of an operand 664/170, passage endpoints 629/345, state at geometric junction 628/357, state at insertion on line 445/236, placement of scope exit 366/208, state when a parameter arrives 209/125, branch condition 89/54, duration of a loan 43/13, move building 25/12, reason changes 5/5, move result 3/1
2026-12-24T03:44:56Z bands1 strand geometry 4706 programs, cases/programs sections 9280/2556, outlines 7304/2556, damaged 7304/2556, exact target 2881/997, overlap with target 5058/996, divided 1217/779, error row 339/140
2026-12-24T03:45:02Z bands2 strand geometry 4706 programs, cases/programs sections 9280/2556, outlines 7304/2556, damaged 7304/2556, exact target 2881/997, overlap with target 5058/996, divided 1217/779
2026-12-24T03:45:08Z Separate instruction proofs (original raw and matched counts also kept) strict-086ad00f all [10399, 2648] 0 groups (cases/programs) 
strict-086ad00f measurement [4488, 1647] 10 groups (cases/programs) read and write on one mark 833/530, discriminant and move on one mark 757/594, kind 13 names no unused holder 692/375, direct guard store to the named holder 580/95, untracked reference instruction 551/205, no longer live at entry of arm 387/142, reference made for a guard 338/127, compiler raw pointer type 225/17, judge names predecessor 121/25, different declaration 4/3
strict-086ad00f review [5911, 1869] 16 groups (cases/programs) release of a loan 994/342, target and holders of a loan 748/344, destruction and remaining value 677/404, destination of an operand 664/170, passage endpoints 629/345, state at geometric junction 628/357, state at insertion on line 445/236, placement of scope exit 366/208, state when a parameter arrives 209/125, origin and destination of a borrow 205/60, operand classified as read 181/142, branch condition 89/54, duration of a loan 43/13, move building 25/12, reason changes 5/5, move result 3/1
2026-12-24T03:45Z Freezing the exact tree measured as bands2 before #39. Reference bracket path check originally assumed constant row spacing (2587/616 mismatches). Checking against independently laid out code rows, 339/140 real sloping-end errors in bands1, 0/0 in bands2. Neither excising a piece nor shifting one escapes the check on 7304 outlines. Scope exits compared by MIR instruction and place. Zero lost instructions, 234 duplicate leaves removed and 70 duplicate drops, 83 different drop frequencies (e.g. block_break_skips_move_1286 u moved on one path and retained on the other, one conditional drop at the post-loop join L30). Of 12183 restricted sections in gaps7 and bands2, 12181 on accepted markers in the same function and two not asked in type_ever_larger (timeout).
2026-12-24T03:45:34Z 086ad00f replay shows 5911 (+1 destruction in learner/generics_stack_limit, raw and first matched also +1). The same strict question within its own unchanged replay changes from contradicted to undecided, preserved in trace-replay.json. #39 sample already drawn, seed 20261224 sorted raw review records with random.Random.sample. No new product work until published.
2026-12-24T03:45:34Z Follow changing reference targets along the strand and stop jump exits at their target
