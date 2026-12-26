# What the reader sees

## 09:02 UTC · 143 · One list of lenders, two different paths

On `field_two_lenders_arms_1354` L28, **t** gives back **s2 and s1** in one item, then **s1 and s2** in another. Each item joins one loan from the first arm to one from the second. See also [lenders.rs](controls/lenders.rs) L4 with reborrowed arguments, and L21 with owned Strings. Compare the same order on both paths at L10.

After the arms meet, the compiler can have the same end point for two loans whose **beginnings** can never occur together. Matching each action to its end point and checking that the same word is used for the last holder misses their incompatibility. `lenders` opens the tooltip, identifies the checked facts of each displayed item, requires a definite end with a known last holder, and checks that each lender name is present in the actual item. For a list naming exactly one known loan per distinct spelling, look up every issuance point directly in the compiler record. Report a pair if neither point can reach the other on the control flow graph. This can miss alternatives in a loop or names shared by different places.

The full measurements before and after the change to reference destinations agree, in main / rare / generated.

* Single names 8,827 / 120 / 1,646. Lists with ambiguous origins 54 / 1 / 4. Lists checked 720 / 13 / 64. Of these 203 (99) / 0 / 3 (2) join incompatible lenders. The same holder, kind and set of lenders recur on the dot in 1 / 0 / 0 cases.
* Of the checked lists, 12 / 0 / 0 also specify a time for the release. In 2 / 0 / 0 of those, the loans still start on mutually exclusive paths.
* Caught erasing the lender names on 393 / 9 / 63 pages. Caught hiding individual releases 1,907 / 33 / 714, lists 393 / 9 / 63 and ambiguous items 47 / 1 / 4.
* The earlier finding counted 200 claims in the main drawing at cc420b831. I compared the same 4,706 names. Applying that exact rule on ed226315b adds three sites and loses none. The additions are `branch_extended_temp_1397` L115, `no_crash__arrows_many_on_a_line` L18 and `straight_display_windows_1966` L145. A first count of the visible items required no time qualifier and found 201. It missed `inline__iterator_holders_branch_loop_bypass_a_named_iterator` L4 and `p4_iterator_review` L61. In both, **After the last pass** restricts when the two loans supposedly end together. The two origin sites still exclude one another.

[All reported sentences with loan numbers and compiler locations](lenders.tsv). [Open with the core](for-the-core.md). No sentence changed.

## 08:58 UTC · 95 · A write to the reference or a write through it

In [referent.rs](controls/referent.rs) compare the move on L3 with the reassignment on L22. The arrow from **value** and the filled drop triangle on L3 used to point to **r** itself. The compiler's destination is local 3 followed by a dereference. The header distinguishes **r** from `*r`. The holder cannot be reassigned and remains usable on L4.

A column can play both roles. The old layout used the same centre for all the destinations on a row, even when the thin line was separate. The arrow checks ensured that the head reached the expected dot. They had no way to notice that both were on the wrong stroke. Choose the destination from the projected place in the transfer, old-value drop or assignment, relative to the actual places of the column. Leave enough space for the entire head between the strokes when entering from the left. Use this position in the obstacle list and reservation of the route, the drawing of the dot and the pointer target.

In Chromium, `referents` samples a straight section with `getPointAtLength` on either side of the event. Check the visible dot, the point beyond the head in the direction it faces and the actual triangle. When a strand meets the binding at its end, the two have a common point. Count this separately. On the 4,706 / 73 / 4,510 pages, where the strokes are distinct, the following marks sat on the wrong side.

| Picture | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Transfer | 14 (10) | 0 | 0 | 0 |
| Borrow | 7 (7) | 0 | 0 | 0 |
| Assignment | 75 (54) | 1 (1) | 0 | 0 |
| Loan received | 2 (2) | 0 | 0 | 0 |
| Destruction of old value | 9 (6) | 0 | 0 | 0 |
| Combined writes on one dot | 21 (16) | 1 (1) | 0 | 0 |
| A write and an outgoing return on one dot | 277 (184) | 1 (1) | 0 | 0 |

An intermediate layout let a return of the loan leave from the position of the last write. The reader identified 18 (13) / 0 / 0 returns from the wrong dot. An assignment through the reference can also be its last use, as on L11 of `learner__structs_field_borrow_until_break`. Looking at writes alone leaves the return attached to the assigned field. Use the last named holder of that loan as its origin. The arrow now starts on the holder in all 331 / 1 / 0 such cases. Caught moving that start on 191 / 1 / 0 pages.

A line ending at a write can also miss its own dot when the dot moves across. The position is now decided before drawing the strokes. A continuing holder stays alongside. One that ends there in that arm reaches the action. `terminals` checks 32,976 / 542 / 22,071 visible line ends on marked rows, from 0 / 0 / 0 previously to 13 (10) / 0 / 0 in the trial to zero. A leg at the end of a branch can join a continuing line at a vertex on a row where another arm has an action. See `borrow_ends_at_condition_exit_1525` L70, x70 and x120. Checked 13 / 0 / 0 such joins independently. Caught separating a terminal from its dot on 4,672 / 73 / 2,547 pages. In the geometry test trim the portion of the approach inside a shared dot before judging its distance from the vertical. The nearby continuation, unmarked crossing and stroke alongside still fail in the negative controls.

When the strand and its holder **both** have actions on the last row, joining the thin line back to its holder would leave the other dot unattached. On the intermediate layout this happened at 60 ends on 29 pages in the focused set and three ends in [finish.rs](controls/finish.rs). See `reassign_through_ref_in_branch` L10. Let the strand start and finish at its own action. Checked 271 / 1 / 0 such ends on the full sets and the six returns in the control at both 100% and 85%. Caught pulling the referent away from its own endpoint on 181 / 1 / 0 pages.

The count of actions stayed fixed. Two additional assignments now have a straight strand beside them, bringing this check to 77 / 1 / 0. The old value and the transfer now meet on the same strand in 6 / 0 / 0 instances. No case of the base of a head lying across its holder. Kept direct transfers 41 / 3 / 38, borrowing arrows 181 / 3 / 0, assignments 56 / 3 / 38 and receipts of loans 155 / 3 / 0 on their binding. See `advanced_deref` L6 for `*z = &c`, `deref_assign_copy` L6–8 for repeated copies and the rare `exclusive_capture_fields` L13 for a write through a captured field. The 81-page focused set includes all 57 drawings with a misplaced mark beside a separate stroke, and all 73 with that fault or two writes merged.

[slot.rs](controls/slot.rs) and [turns.rs](controls/turns.rs) include a write before and after rebinding, and one on another path. When both happen on the same line a single ordered explanation still needs two landing places. On the controls, all three pairs of writes, previously merged, now have two visible and reachable circles with the right head at each, even where the strand had already ended. All 23 wrong positions with a separate strand on the three controls are gone. Checked the controls and the focused set also at 0.85. Caught losing a second circle on 194 / 2 / 0 pages and placing a holder under an indirect head on 17 / 0 / 0 pages. Exchanging destinations caught on 10 / 0 / 0 transfer, 7 / 0 / 0 borrowing, 6 / 0 / 0 drop, 55 / 1 / 0 assignment and 2 / 0 / 0 loan receipt pages. The test also exchanges the corresponding direct destinations. All words unchanged.

The saved geometry reader now counts all circles for physical contacts and one action for each explained mark. Counting a separate drop per circle had reported 32 missing triangles on the extra binding circles. The test moves a triangle from the referent to the binding and requires that the drop check fail. The reader rejects coincident circles and distinguishes two elements with the same ID. Comparing by page, rule and mark, four warnings about backtracking disappeared and no warnings were added. Coordinates in 90 existing warnings moved in main. Route findings were unchanged. All 7,200 drawing and 1,128 route mutations caught. All 388 active library tests passed.

## 08:29 UTC · 79 · Hover along a borrow into a named holder

In [delivery.rs](controls/delivery.rs) L2, **h** reborrows what **y** points to on the arrow, but borrows **y** itself on the dot. The mutable version on L19 names different loan numbers at the same receipt. A temporary borrow of a reference slot followed by a reborrow of the underlying value can have only one arrow. The two explanations select different steps. A check against each step separately can accept both.

`delivery` pairs an unqualified named loan on an arrow with a unique receipt on the column it reaches. Match body, column, compiler point and projected **destination**. Do not assume the same loan number, mode, borrowed place, or even that there is a loan number at both ends. Compare these choices with the two texts read from the live tooltips. A distinct source or mode in the evidence has to make a visible difference to be reported.

* 3,408 / 50 / 1,380 such pairs in main / rare / generated. Before and after the new landing positions the same 14 (7) / 0 / 0 have this disagreement. No other difference in the mode or borrowed place alone. Caught changing one agreeing receipt on 1,262 / 18 / 852 pages.
* 53 / 0 / 0 pairs agree on a mutable borrow whose final binding is shared. L24 is a control for that case. Agreement is only one question about a coercion.

[All disagreements](reborrow-receipts.tsv) and [upstream handoff](for-the-core.md). Open. The page still displays the original words.

## 08:29 UTC · 134 · Two exclusive borrows with no end between them

In [unused.rs](controls/unused.rs) the first two functions differ by the way they introduce **a**. Both introduce the next exclusive borrower on the following line. Point at **s** and the first loan. Only the second function shows how that loan ends before the next one. The third function actually uses **a** and serves as a control.

A place can regain the right permissions in the core even if the explanation for getting them back never reaches a mark. Matching an arrow to its two dots and reading back the claims misses a missing action. `releases` finds named loans with a drawn introduction and an explicit visible end for lack of later use in the compiler comparison. It retains the same body and loan through all subsequent transfers, including cases with several possible end points. It asks for **at least one** painted, explained return or end of this loan anywhere on the page. A stricter check of the row or of each alternative may find more.

On all three suites before and after the change to reference destinations the counts are identical.

* Ends at creation 11 / 0 / 28, missing 11 (6) / 0 / 28 (24). These include unused bindings inside tuples, nested returns and patterns with guards.
* Later ends 3,438 / 60 / 1,149, missing 1 (1) / 0 / 0. This last case has a visible change of line state alone. Caught hiding the only explained end or all its alternatives on 1,175 / 23 / 837 pages. There was no visible end in the first group to remove.
* [All 40 sites](unused-ends.tsv) and [the question for the core](for-the-core.md). Open. The page receives no such end to place. The captions are unchanged.

## 08:25 UTC · 126 and 128 · Two bullets that cannot both be true on one path

On L2 of [choices.rs](controls/choices.rs) the dot for **x** lists two moves into that binding. At **t.1** the two moves have different destinations. On L17, pointing at **r** reports the read of **r** and a read of the content of each variant. No value of **r** has both contents. The three bullets have the same underline.

Each individual assignment, transfer or test has a witness. Ordering the witnesses and checking their source spans independently cannot show that two of them are alternatives. For each pair of definite bullets of one kind at the same dot, `choices` reconstructs all contributing compiler points from the checked steps. It looks for a path in either direction from any contributor in one group to any in the other. A loop can supply such a path. Where there is none, open the real tooltip, inspect both bullets, their superscripts and the immediately preceding headings of their groups. Report the pair if the headings are the same or both absent.

Each cell gives main / rare / generated. Counts are pairs, with affected pages in parentheses. The fourth column counts pairs among **all** alternatives with identical keys or none. The fifth is the report, regardless of keys. The last column counts pages where hiding the second item of a compatible pair was caught. All measurements agreed before and after repositioning reference writes.

| Kind | Can follow | Alternatives | Same or no number | Same or no heading | Hidden item caught |
|---|---|---|---|---|---|
| Receipts | 152 / 2 / 1,367 | 257 / 2 / 2,329 | 22 / 1 / 79 | 256 (144) / 2 (2) / 2,329 (1,478) | 78 / 2 / 885 |
| Transfers | 118 / 3 / 600 | 39 / 1 / 1,367 | 25 / 1 / 83 | 39 (23) / 1 (1) / 1,359 (655) | 86 / 3 / 408 |
| Loans | 548 / 5 / 2,736 | 122 / 0 / 15 | 0 / 0 / 13 | 122 (13) / 0 / 15 (14) | 266 / 5 / 1,785 |
| Reads | 96 / 17 / 235 | 0 / 0 / 36 | 0 / 0 / 36 | 0 / 0 / 36 (36) | 40 / 3 / 175 |

A number can show which part of the source was used, even in the absence of a heading. It does not say when a statement holds. Many of the 4,159 reported pairs have different keys, including genuine presentations of the two branches side by side. The count measures the pairs needing review. Removing distinct conditions on an alternative pair was caught on 1 / 0 / 0 receipt pages and 0 / 0 / 5 transfer pages. No such pair with different headings in the other two groups. [Sites and controls for the core](for-the-core.md). Captions unchanged. Open.

## 07:24 UTC · 130 and 131 · What remains to drop on every path

[Two fields, empty variants and a field with no drop glue](controls/survivors.rs). On L14 either the left or the right String survives. The end of the owner's line shows no drop at all. On L44 only fields without drop glue could have moved. The String always survives. Its triangle is hollow. If the same other field moves unconditionally on L47, even that triangle disappears at L49.

The explanation decides about the two conditional members independently. Omitting both can lose a fact common to the alternatives. A separate frequency decision counts moves of non-dropping fields against the entire product. Testing the individual decisions, the presence of each allowed omission, or drawing the requested triangle faithfully all miss the problem.

`survivors` tests all maximal incoming compiler paths recorded for the cleanup. Look for an initialized, present parent of an actual elaborated drop on **each** arrival. A possible different variant cannot establish this. Check every dot at the cleanup together, with the browser's computed fill and outline. Count unguarded whole-product drops only when both the original evidence and the elaborated ladder say Always. Where one dot also stands for a second exit, require a sign without requiring a filled one. For example, `inline__drop_glyphs_the_fields_of_a_moved_owner_end_plain_with_it` L8 has an unconditional drop at point 41 but none at point 45. The hollow sign is right. Repeated before and after the stroke change. No changes in counts, captions or requested signs.

* A common surviving part 71 / 0 / 115, all with signs. Different surviving parts 18 / 0 / 3, of which 4 (4) / 0 / 2 (2) have no sign. These include array patterns, nested tuples and or-patterns with and without a guard.
* Sites sharing their dot with another exit 7 / 0 / 0. Intact products 610 / 5 / 47. Across a possible partial move 5 / 0 / 0, including 5 (4) / 0 / 0 shown with hollow signs only.
* Caught removing signs on the same part 49 / 0 / 115, different parts 12 / 0 / 1, a shared exit 4 / 0 / 0, an intact product 415 / 4 / 47, a retained product 4 / 0 / 0, and making unconditional signs hollow 415 / 4 / 47.

[Open with the core](for-the-core.md), including all sites, bodies and points. At these locations the drawing never receives a claim of a certain cleanup. Adding a filled sign independently of the answer on hover would contradict that answer.

## 07:24 UTC · 60 · A change along the binding itself

On `aggregate_hold_end_1941` L141–143, **a** changes on the line of the else. The upper piece mentions keep, the lower one r and keep. Each claim holds at its own point, 35 or 29. No execution can see one and then the other. The same problem affects r in a different branch, fields of partial values and t on L4–6 of `mixed_move_lines`. In [chains.rs](controls/chains.rs) see the gap in text beside the else on L9 and, below, a real sequence.

The layout matched the two strokes at the contracted row. The caption checks and the test for the path through a reference's **other** stroke could not see an uninterrupted change of state on a binding. Before joining adjacent stretches with the same claim, compare the actual incoming and outgoing instructions across a change. A single contact with two active claims needs a possible path. Keep a gap in both the visible line and its pointer target if neither can lead to the other. A dot, a fork or a waiting segment already shows a boundary.

Independently, `chains` inserts the compiler edges themselves as vertices so that two arrivals at the same node need not be interchangeable. It finds actual contacts from the outer SVG strokes, allowing for double lines, and tests both sides at 1, 3 and 4.5 px with `elementsFromPoint`. Of 33 / 1 / 0 changes between exclusive arms, 33 / 1 / 0 appeared continuous before and 33 / 1 / 0 are now separated. Kept 3,750 / 48 / 3,758 changes on possible paths joined. A loop can be retested at the end of a pass. `if_inside_for` L12 is a useful contrast. From point 66 to 55 one has to go through 82 → 24 and into the body again. A first test on unrestricted compiler paths took this to be a genuine continuation. Check paths without going back first. If a path needs a back edge, validate the occurrence edges of the drawn pass against the compiler. Kept 114 / 0 / 85 actual retests joined. Separated 19 / 0 / 101 requiring another iteration of the body. On a selection of 78 pages tested at 1 and 0.85, 120 of the latter and 34 exclusive changes remained open, while 20 loop retests and 534 other continuations stayed together.

The test also counted 16,426 / 276 / 7,952 pairs at dots and 3,429 / 44 / 325 at junctions separately. Caught 21 / 1 / 0 planted false joins of exclusive arms, 16 / 0 / 39 false joins across iterations and 1,147 / 20 / 672 false gaps. All words unchanged.

388 active library tests pass. No archived drawing or route differences. Caught all 7,200 drawing and 1,128 route corruptions sampled.

## 06:46 UTC · 54 · A frame surrounds the closure it describes

The old layout drew a frame across the entire timeline. It compared the **rows** of the first and last expression, so two closures on one line could look like parent and child. The old frame check matched a border to the evidence for one body. It also required the visible and hover rectangles to agree. Neither condition excludes a foreign mark inside those rectangles. The same problem can put the closure's incoming dot above the border, or leave a return arrow in a common gutter. [frames.rs](controls/frames.rs) varies whether a drop is inside the closure, nests one expression and places several empty closures on a single line.

Order bodies by the start and reverse end of the original expression. Lay out each closure's columns together. Give arrows to the caller a gutter in the **same** body, even with no named column. A parent's border includes the reserved space of all its descendants. Keep that space until the parent ends. Use the rows of raised headers too, or a dot of the preceding function can fall under the top edge (`rv3_facts_review_1833` L106). The extent includes signs, shafts and bends from the chosen routes. Each border keeps a separate seven-pixel target.

On the 1,265 pages found by the first measurement, all the frame tests passed at 1 and 0.85. [borders.rs](controls/borders.rs) puts siblings on a parent's closing line. It had three overlapping sibling pairs and two frames unreachable on both sides. Both counts are now zero. In fifteen further examples varying depth, same-line placement and the kind of result, 345 of 435 unrelated pairs overlapped, with 26 borders unreachable. Now all 435 are separate, 165 nested pairs remain nested, and all 135 borders are reachable.

Actual overlaps included `learner__iter_for_each_builds_line`, `learner__methods_hit_current_player`, `learner__option_or_else_with_default`, `rv3_1954_inline_calls` and the ten pairs on `adjacent_captures`. The four generated pages have a guard and a closure with parameters (0241, 1724, 1844 and 2446).

`frames` obtains the two original byte ranges from closure evidence. Check the real borders in Chromium and try both sides with the pointer. Compare the centre of each header, dot, sign and arrowhead with the actual frame. Then check the whole mark, including glyph extents, both ends of arrows, bracket outlines and lines. For possible intrusions from outside, follow the browser's individual paths at one-pixel intervals. An empty corner of a bounding box need not touch the frame. Admit the marks of a true descendant. Checked 6,529 / 503 / 35,588 local marks. In 844 / 30 / 786 frames there were 774 / 45 / 8 pairs of disjoint expressions and 34 / 6 / 61 parent and child pairs.

| Picture | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Overlap between disjoint closure expressions | 5 (4) | 10 (1) | 4 (4) | 0 |
| Dot inside another closure | 1,586 (517) | 80 (16) | 3,994 (717) | 0 |
| Dot outside its own frame | 107 (63) | 31 (11) | 640 (290) | 0 |
| Borrowing sign inside another closure | 462 (232) | 9 (1) | 336 (197) | 0 |
| Borrowing sign outside its own frame | 140 (105) | 1 (1) | 209 (137) | 0 |
| Function sign inside another closure | 492 (256) | 5 (1) | 1,208 (407) | 0 |
| Function sign outside its own frame | 0 | 1 (1) | 229 (116) | 0 |
| Arrowhead inside another closure | 901 (434) | 59 (15) | 4,821 (682) | 0 |
| Arrowhead outside its own frame | 26 (20) | 10 (1) | 124 (77) | 0 |
| Header inside another closure | 0 | 0 | 16 (12) | 0 |
| Header outside its own frame | 1,295 (504) | 71 (17) | 5,020 (717) | 0 |
| Dot escapes in part | 0 | 3 (1) | 10 (10) | 0 |
| Borrowing sign escapes in part | 35 (24) | 3 (1) | 38 (36) | 0 |
| Borrowing sign enters an unrelated frame in part | 18 (16) | 0 | 519 (292) | 0 |
| Function sign escapes in part | 26 (16) | 2 (1) | 63 (38) | 0 |
| Function sign enters an unrelated frame in part | 4 (3) | 0 | 110 (75) | 0 |
| Arrow escapes in part | 522 (329) | 20 (6) | 1,249 (349) | 0 |
| Arrow enters an unrelated frame in part | 179 (91) | 55 (5) | 365 (108) | 0 |
| Bracket escapes in part | 6 (5) | 2 (1) | 137 (53) | 0 |
| Bracket enters an unrelated frame in part | 309 (154) | 11 (4) | 314 (72) | 0 |
| Line escapes in part | 120 (63) | 36 (11) | 684 (290) | 0 |
| Line enters an unrelated frame in part | 3,590 (526) | 167 (17) | 4,640 (389) | 0 |
| Branch line enters an unrelated frame in part | 141 (63) | 0 | 212 (73) | 0 |
| Neither side reachable | 1 (1) | 3 (1) | 0 | 0 |

Caught moving two independent frames over each other 137 / 2 / 8, moving the child outside 25 / 1 / 61, bringing in a foreign dot 528 / 17 / 717, shifting the edge of a header across the border 504 / 17 / 717 and moving a dot outside its own frame 504 / 17 / 717. Also caught running a foreign line through the frame 531 / 17 / 389 and disabling both sides of the border 531 / 17 / 717. No changed words.

Both sets of body-local reasons are identical under `closure_frames.py`. The 17 / 3 / 2,144 bodies without a border are all async polling functions in compiler MIR. The reader recognized all but 24 nested functions directly. Their short fn names and explicit receiver signatures identify all 24 (23 qualified async bodies and one unqualified generic `inner<T>` in 1430). No changed archived routes. Of 1,031 / 64 / 6,105 new drawing reports, 1,031 / 63 / 6,075 concerned the same marks in different positions. One more backwards bend on `adjacent_captures`. Of 30 new and 99 resolved generated reports, 13 / 7 concern backwards bends, 5 / 6 lines alongside arrows, 2 / 5 a bend on a shaft, 1 / 6 overlapping heads, 5 / 25 a shaft over a head, 4 / 7 close arrows. Also resolved 39 marks outside the page and four other reports. In Chromium on generated pages, covered centres fell from 86 to 83 and partly covered heads from 118 to 114. These are changes for the separate routing checks. No regressions in the order, crossings, names, exit placement, skipped rows, detached strokes or use of blank space.

387 library tests pass. Caught all 7,200 archived drawing and 1,128 route faults sampled. On `p4_arm_review` where sampling changed, tried all available faults and caught 2,350 + 107.

## 06:18 UTC · 120 · Right colour on the wrong s

The code and its column can have the same colour. The underline can cover precisely its assigned text. Is the **name** in the underline the one whose action this item describes? [hygiene.rs](controls/hygiene.rs) gives two controls. In the first the free s in a macro's definition moves, and the s passed to the macro is borrowed. In the second it is the other way round. In both, the free name's action underlines a spelling that refers to the argument.

`spelling` follows the finished item through its sentences to an action on a whole binding in this column. On hover, if there are visible tokens of that spelling belonging to the same body under its lines, compare their computed fill with the column. A name inside a closure can denote the closure's own capture. An unrelated subscript in a header does not change the source spelling. Checked 2,591 / 44 / 7,013 copies, 17,931 / 167 / 13,000 loans and 4,909 / 114 / 21,368 moves with such names. Detected changing the ink on 1,358 / 25 / 2,782, 3,858 / 41 / 4,413 and 2,064 / 32 / 4,510 respectively.

| Source action | Main | Rare | Generated |
|---|---:|---:|---:|
| Underlined Copy names another column | 1 (1) | 0 | 0 |
| Underlined loan names another column | 1 (1) | 0 | 0 |
| Underlined move names another column | 0 | 0 | 4 (4) |

The counts are the same before and after the change to joining strokes. All six are **guard** bindings on this branch. See `aggregate_hold_end_1941` L154 (pair₂), `p4_arm_review` L40 (held₂) and both spellings of each of the Result and Either examples in the generated guard tests (r₂). On j9432's eval4 pages these six subjects each have both compiler locals in one column. Its older evidence predates per-item links. Matched those six actions by body, point, place and method, checking the item with the same wording after removing the repeated-name subscript and a range covering the same name. The older range at `?` includes that character. On those six actual pages all six underlined names matched their columns with the same Chromium check and all six changes of ink were caught. This is a separate comparison, with no change to the totals above.

The macro controls still need the two original spans. See [the core handoff](for-the-core.md). No words or colours were changed for this observation.

## 06:14 UTC · Two alternatives meet after their actions

At L46 of `rv3_value_origins` the two sides of a fork turned towards each other before reaching the dots for the copies. In the graph they reach the **same** node of the contracted row. At that node points 5 and 8 are still two different actions. One dot was 25 pixels from where its incoming stroke ended. Testing whether the mark and the line had the same owner, or comparing the individual end positions with the common node, accepts this. [Two small matches](controls/meeting.rs) produced the same gap on L5 and L14.

While choosing the positions of the joins, retain a leg through its own action if its last interval identifies a unique dot in that slot. The join into the shared continuation is then **below** that dot. This works whether or not the actions have distinct branch labels.

`detached` follows the live SVG strokes of a binding to each later use, move, copy, borrow or test. It checks visibility and the actual ends of dashes near the dot. Of 26,851 / 436 / 24,222 owner uses, those without an arriving stroke went from 1 / 0 / 1 to 0 / 0 / 1. Where one point identifies one arrival and one of several dots on a row, follow that particular stroke. Of 12 / 0 / 0 such arrivals, 1 (1) / 0 / 0 missed their dot before, 0 / 0 / 0 after. Both cases in the reduced control now meet. Caught hiding the arrivals at an owner 4,480 / 67 / 2,536, at a reference 2,259 / 27 / 687, displacing one particular leg 6 / 0 / 0 and ending a visible stroke too early 4,030 / 64 / 2,439. No changed words.

The 7,153 / 64 / 2,741 reference uses include the two unresolved arrivals on the same generated page as before. See [the core handoff](for-the-core.md) for these and the remaining owner. On those uses the input states end before the gap. The page has no leg there to place. As a separate screen 130 / 3 / 12 scope dots for Copy values and 226 / 3 / 4 for others lacked an incoming leg. The absence of a visible stroke at a scope end alone does not say whether the value should have survived.

The saved geometry reader followed only the primary leg on a joined line. Follow inlets on the **same** row too, for checking both continuity and impossible paths. Rechecked both sides with that reader. One existing report on a silent interval moved. All other reports unchanged. All 7,200 drawing and 1,128 route faults detected. The fault which removes a dot at a join was no longer sampled on this page. The legs now meet below it. Applied every available fault there, caught 1,800 + 116. 387 library tests pass.

## 05:52 UTC · 46 · One choice has the same side across columns

For the same fork each column independently gave the straight line to the path with the furthest event, then to the one whose code came first. A field moving early could change that choice. The old comparisons checked the right, place, brush and justification of each line by itself. In `learner__lifetimes_field_write_after_view` on L9–10 the very same pair of sites (body 6 points 17 and 32) had the opposite order for the owner and its fields. The screen includes other variables and longer forks. In `inline__field_arms_failed_guard_releases_before_the_next_payload_move` on L5 both sites 3 and 9 can be reached from **both** arms. A site after a join needs its own input in this comparison.

There is another way to miss this. In `let_ref_arms_1069` the fork between arms 0 and 2 is visible in x at L37 and in z at L35. Ordering simultaneous pairs on each row independently still let them disagree. And in `inline__drop_glyphs_complementary_flags_and_exhausted_fields` L3–8 a branch switched sides within one column. Follow each decision from start to finish, including when two of the dots are the last sign of that decision.

Before allocating space, compare all simultaneous pieces in a body. Tie the direction of the same pair of sites on the same inputs, and of shared arm choices. Compare dots at separate sites too. In `inline__guard_attempt_guard_stub_another_transfer` L4 the Ok and Err actions on s and x₃ have separate sites 6 and 51 on the **same** arm. There is no simultaneous stretch after the dots. Preserve a continuation through a junction where compatible. A whole set of related pairs can reverse together. Choose slots for the pieces, dots and inlets with those directions. Use the order in the column with the most lanes to break ties. A majority vote for each pair can produce a cycle. When a change resolves more cycles than it creates, change the whole group together. A stroke can stand for arm 0, then 2, then 3, beside an arm 1 in another field. No single slot on one side of arm 1 can express that order. When a single slot for every stroke would force incompatible directions, allow bends at changes of inputs and plan the order with those shorter strokes. The original event order and grouping still determine the captions. Choose a different slot for each join on a row. Two joins may prefer the same slot without themselves being the same action.

`sides` uses the compiler's arm groups, and the evidence for each separate interval of a caption. At the midpoint between displayed rows it compares the browser positions and tests the actual ink within five pixels, allowing for dashes. Of 27,771 / 354 / 14,431 comparisons, there are 5,774 / 73 / 3,460 groups of matching sites shared across columns and 4,711 / 57 / 2,816 shared arm pairs. Before the change 131 / 0 / 92 of the site reversals were between columns of the same binding. `crossings` traces separate paths in Chromium, including inlets, and looks for exposed intersections without a shared endpoint. It found 21 / 8 / 0 crossings here. `points` uses the centres of the actual circles on 264 / 10 / 173 simultaneous pairs. It found 28 / 4 / 0 site pairs and 8 / 0 / 16 arm pairs shared between columns. Following 3,376 / 47 / 1,804 decisions across rows or from dots to strokes added 174 / 0 / 144 comparisons of a decision across both shapes.

| Picture | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Two-way fork with a waiting side | 154 (128) | 4 (3) | 306 (306) | 0 |
| Site on a particular input | 1,040 (327) | 12 (4) | 771 (329) | 0 |
| Arms of the same decision | 890 (307) | 10 (3) | 570 (328) | 0 |
| Same decision followed across several rows or between strokes and dots | 386 (276) | 6 (3) | 125 (118) | 0 |
| Pairs of dots at different sites | 1 (1) | 0 | 0 | 0 |

Checked 44,220 / 609 / 24,305 positions for visible ink. Caught moving one side of a fork 679 / 9 / 608, a site 1,033 / 11 / 737, an arm 945 / 9 / 692 and a continuing arm 1,582 / 17 / 800, hiding the ink 2,353 / 24 / 1,860, reversing a dot by site 13 / 2 / 0 and by arm 8 / 0 / 16 and adding a crossing 2,356 / 24 / 1,860. No changed words.

The 62 initial controls pass all previous checks in this run. [successive.rs](controls/successive.rs) checks different fields of the same tuple, [sides.rs](controls/sides.rs) includes a three-way match, and [rowdots.rs](controls/rowdots.rs) has alternatives left only in the dots. The 672 examples selected by earlier reversals also pass at scale 0.85, including 1,208 decisions across rows and 23 new or remaining crossings. The full runs caught closing a crossing 11 / 2 / 0 times. There are 387 passing library tests.

The geometry reader used to insist that an inlet was diagonal. Changing the order made four inlets vertical, including t on L8–9 of `two_question_exits`. An inlet must **start outside** the common stroke and **end on it**. Checking both ends reads all four. Drawing totals stayed fixed by set. In main the warnings about an arrow lying along a line fell from 20 to 17 and those about an arrow doubling back rose from 267 to 270. Chromium found one fewer covered arrowhead on main. The inactive stroke warnings still include 16,206 / 427 / 54,361 pointer misses on strokes without captions.

Route warning totals stayed fixed in main and rare. Generated has one fewer “arms on one line”. A change from a main slot to a side slot still changes some identifiers and there can be several strokes of the same kind on one row. For example on L80–83 of `edition2024__assignment_review_p4` both before and after, point 10 leads to 9 and 23 while 14 leads to 13 and 28. The former now has a #2 suffix on its side lane. The archived drawing and route tests caught 7,199 and 1,128 sampled changes. On the two pages where sampling changed, trying every position caught 1,768 and 137.

## 05:28 UTC · 117 and 118 · Where a short loan ends

`endpoints` follows the displayed bullet through the source steps to the Lend event. Read “until it returns” in the actual tooltip. Is there a normal successor to the call at that point? There is a second way the endpoint can be wrong. A small operation inside a message may return to the machinery of formatting it. Does the **named** operation ever return on the path on which the argument was borrowed? Check for a macro sign at the start of the failure-only fork. This distinguishes the operation from an ordinary method on that same path. The previous checks could accept a loan and its last point without checking the implied destination of a return.

Of 17,471 / 186 / 21,353 short loans on dots, 34 (20) / 1 (1) / 0 had no normal successor. This includes `shapes__cr_p28_assert_leg` L8 and `argument_of_failing_operation` L13 which also have a failure-only fork. In addition 2 (2) / 0 / 0 named an enclosing invocation which could not return on that path. Caught deleting the normal successor from a passing witness 3,995 / 44 / 4,501. The [controls](controls/evidence.rs) place a call with a diverging type beside a call with an ordinary type and the same diverging body. Only the former is flagged. The assertion on L37 trips the second check separately.

**Upstream.** The page receives the printed endpoint. See [the core handoff](for-the-core.md) for the actual compiler points, and the cases of a conditional recipient (50) and a written name lost before drawing (57). This report changes no production files. The counts remain open on this wording.

## 05:20 UTC · 46 · Keep a crossing distinct from a join

Reordering lanes to keep an arm on the same side raises a second question. What if two unrelated paths must pass each other? In `edition2024__assignment_review_p4` L83 two paths each have **both** successors. Keeping one straight cannot untangle that junction. See also stop in `body_selection` at L13 and r in `let_ref_arms_1069` L35. The old geometry check for coincident lines measures the length of a shared stretch. An X has zero shared length.

Intersect the segments of a column, including inlets, when constructing each group of strokes. Leave a small opening in the leg with more room either side of a crossing. Use one clip on the ink and the pointer region together, in SVG viewport coordinates. Neighbouring openings form a union. They cannot cancel each other.

`crossings` reconstructs each line from its painted path or both sides of the hollow stroke and tests the crossing in Chromium. The joining ends of lines are allowed. At an interior crossing sample the centre, probe across and along the strokes, and require a clear opening. Silent strokes can still obscure another path. Give the browser permission to hit-test their existing paint for this measurement, then restore their pointer settings. A first trial put the clip relative to the group's bounding box. Closing the apparent opening then had no effect. Requiring a hit in the damaged drawing caught that mistake.

| Picture | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Interior crossing with both paths present | 72 (41) | 5 (2) | 1 (1) | 0 |

Of 37,813 / 529 / 21,976 candidate pairs there were 72 / 5 / 1 actual crossings. Caught adding an extraneous leg 2,356 / 24 / 1,860 and closing the opening 41 / 2 / 1. No changed words.

The 58 controls included two crossings, in [crossing.rs](controls/crossing.rs) and `rowdots.rs`. Both showed a continuous X before, and a gap afterwards. Both caught the removal of the gap. The 686-page selection for 46 contains 75 crossings on 41 pages. At both 1 and 0.85 all were separated, and closing a gap was detected on each of the 41. This includes `body_selection` and the four-way junction on L83 above.

385 library tests pass. No drawing or route finding changes in the archived comparisons. All 7,200 + 1,128 sampled corruptions are still detected.

## 04:50 UTC · 42 · A drop leaves by its own path

A heading was required to put the triangle at the tip of an exit stroke. Ordinary jumps often have none. A second problem arose when both arms ended on one row. The renderer decided it needed a separate stroke only by looking at the paths that continued below the row. The old geometry check saw the tick and the two sentences checked out separately. It never asked which drop touched the tail of the move, or who answered when pointing at that drop.

Use the jump of the scope end or component drop even without a heading. Before contracting the row, look for a departing action and a different action that cannot follow one another on that pass in either order. Give the departure its own end there too. A replacement still happens on the path that writes. Reserve a direction clear of the neighbouring heads. Give the tip the same pointer group as the dot. The caption, including the order of all its items, is unchanged.

`exits` compares the paths of the actions in the dot using the compiler's arm groups, follows the SVG stroke to the painted triangle and hit-tests its centre. In the reduction, point 8 on arm 1 moves p.1. Points 4 and 6 on arm 0 leave by jump 3. The triangle now lies on that exit. See also `learner__methods_mut_call_before_condition` L11 for a field, `loop_break_several_locals` L11 for two separate locals needing exit strokes, `rv3_facts_review_1833` L194 for a borrow and `call_arg_before_try_1195` L14 for a temporary.

| Picture | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Drop on the wrong end of an exit stroke | 309 (141) | 9 (4) | 936 (544) | 0 |
| Of these, a move of that place on another arm | 8 (8) | 0 | 34 (34) | 0 |
| Of these, other activity on another arm | 33 (25) | 2 (2) | 77 (65) | 0 |
| No separate end beside a move | 48 (30) | 3 (2) | 259 (230) | 0 |
| No separate end beside other activity | 1 (1) | 0 | 66 (66) | 0 |
| Triangle at an exit tip without a hit | 401 (213) | 12 (4) | 461 (161) | 0 |

13,779 / 236 / 26,722 checks of scope, replacement or a painted exit. Drops at the tips of exit strokes rose from 401 / 12 / 461 to 757 / 24 / 2,345. Caught erasing the departing stroke 85 / 5 / 404, putting its triangle back at the root 358 / 9 / 1,336 and disabling the tip's hover 358 / 9 / 1,336. No changed words.

The geometry reader used to treat the end of the thin tick as the centre of the circle. The two are four units apart along the chosen direction. Measure both, including the actual radius. When an injected fault moves or duplicates an end, keep checking the rest of the dot. When removing a tip, find that particular one by hash and location. Some SVGs paint several ticks before any of their tips.

The revised reader on the preceding pages gives the same drawing findings and catches all 7,200 + 1,119 sampled faults. After changing the layout it catches all 7,200 + 1,128. No extra empty positions or covered heads in Chromium. The edge of one head becomes visible on generated `c1242_triple_result_owned_let_else_guard_borrow` L11. On that crowded row the loan of val to x now has its return track above its start. Keep that example for 83.

The number or order of possible mutations changed on four programs. Trying **every** position on those four caught 3,632 drawing faults and 244 route faults. No change in the route findings on any set. For drawing, 10 messages in main changed coordinates, no difference in rare. In generated 460 new and 478 removed by full message, 5 new and 23 removed by mark and rule. Four additions on the same crowded row (backtracking, short final leg, shaft near head and sign), one backtrack on `c1894_triple_drop_borrow_while_let_same_variant` L9. These are comparisons against the previous drawing, not a clean pass of the older suite. In particular all 16,206 / 427 / 54,361 of its pointer-path warnings concern silent strokes without an explanation.

For integration with j9432's 3960630d8 keep its separate aggregation per target in `Mark::drops`. Use `spur && r.jump.is_some()` to decide the target. The heading can still distinguish cases **within** that target. A replacement keeps its separate treatment.

## 04:08 UTC · 60 · One path through a reference strand

The main strokes separate the arms. The thin stroke beside them followed the outer envelope of the reference until the end of its use. A reassignment and a switch of arm could both change the hover without breaking the stroke. The previous checks matched each section to its own compiler sites and verified that the pointer regions tiled the outline. Neither checked a path through the sections. Even a single caption can stand for several successive intervals on incompatible arms. In `aggregate_hold_end_1941` the caption of `keep` spans L139–145, changing from point 35 in arm 0 to point 29 in arm 1 on L142. See also the change of named target in `branch_mut_lend_move_1132` L10 and the change from `s` to `other` in `branch_entrances` L29.

Keep the graph for one pass of the body, before contracting points to rows. Preserve the separate ways out through a cleanup and the final test of a loop. Give each edge a position of its own between instructions. At each boundary keep only sites still reachable from the start of the connected strand. If none survive, begin a new stroke with a 12 pixel gap. Keep the pointer regions at their original rows. A real reassignment can change the named target without a break.

`strands` checks the occurrence edges against the compiler witness, reconstructs which intervals support each hover and tests the browser's actual stroke at one-pixel intervals along its pointer paths. An ordinary dash gap is three pixels. Test for eight consecutive empty pixels, including inside a caption. Require a break only if no path goes through.

| Impossible join | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Different named targets | 11 (7) | 2 (1) | 0 | 0 |
| At least one waiting caption | 752 (399) | 5 (2) | 486 (142) | 0 |
| Other adjacent captions | 136 (81) | 7 (5) | 716 (188) | 0 |
| Inside one caption | 74 (52) | 0 | 88 (42) | 0 |

9,269 / 93 / 17,826 joins checked. Of the bad joins 22 / 0 / 41 required looking back beyond the preceding interval. Painted a false bridge on 336 / 7 / 230 pages at a caption boundary and 30 / 0 / 36 inside one. Cut a genuine connection on 906 / 9 / 367 and 1,129 / 14 / 352 respectively. All faults detected. No words changed on 344,926 / 5,739 / 543,227 marks. `strand_paths.py` independently passed 10,912 / 113 / 9,783 sections and rejected deleting and moving the pointer regions on 7,361 / 70 / 2,996 outlines. The earlier archive rules found exactly the same messages as before this change and caught all 7,200 drawing faults.

## 03:29 UTC · 47 · A skipped piece points to the code it passes

The declaration supplied a name and also served as the default underline for the stretch. Each link passed a byte-for-byte comparison with that declaration. The comparison missed what “beside” means in a picture. Seen on ordinary skipped arms, early exits and the pointer on the strand of a reference. E.g. the two dashed parts beside `drop(s)` and `let n=s.len()` on the 47 reduction both selected the parameter `s`.

The page now forms the evidence of a waiting mark from the visible rows it spans. Use the written range of the interior lines. Where only an edge between rows is visible choose the adjacent line that mentions the binding when possible. Account for hidden rows, indentation and inserted space. Keep active claims and the words exactly as they were.

`beside` projects the pointer's actual top and foot across to code baselines. It checks that the live underlines cover the intervening code, with at least an adjacent statement on a short stretch. It also compares disjoint stretches for an identical pointer. Counts are affected marks or duplicate pointer groups, pages in parentheses.

| What the hover marked | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Away from the waiting line | 11,962 (2,513) | 183 (24) | 8,147 (1,787) | 0 |
| Only part of its row | 22 (13) | 0 | 0 | 0 |
| Away from the waiting strand | 1,135 (666) | 6 (3) | 730 (249) | 0 |
| Same mark for separated stretches | 1,016 (441) | 11 (4) | 582 (249) | 0 |

All 11,984 / 183 / 8,147 waiting lines and 1,135 / 6 / 730 waiting strand hovers now cover adjacent text. Of those, 10,591 / 149 / 4,472 pass at least one complete written row. The live viewer drew 23,093 / 306 / 16,134 underline segments. It rejected moving a line's first segment elsewhere on 2,514 / 24 / 1,787 pages and a strand's on 666 / 3 / 249 pages. No word changed.

The byte and item comparisons `source_pieces.py` and `hover_links.py` passed for all three runs. They followed 344,833 / 5,667 / 598,360 selections and 495,514 / 7,869 / 912,644 caption inputs. They rejected 32,245 / 697 / 163,830 changed piece numbers.

## 03:18 UTC · 44 · The full sign and the full name need room

The header was measured as if its y value were its centre. It is the alphabetic baseline. Checking the shrunken ink of the italic f and allowing two more pixels of overlap left both targets active on the same pixels. A sign on the previous function's last row can land above or below its dot. Besides the raised borrowing calls in main this affects free-standing function results, including `combinations__src__c0034_pair_option_owned_param_guard_flag`. The separate sign-row change e53245b88 addresses which row an event belongs to.

Measure the ascent, descent and stroke of a name separately from the space for arrow shafts. Keep that space above and below the baseline. A candidate sign, including one tried in the gutter or on a less preferred side of a dot, must clear the name with its full target. `signs` compares the browser's extents for every sign and header across the whole page and tests shared integer points with `elementsFromPoint`.

| Sign on name | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Intersecting boxes | 6 (6) | 0 | 75 (71) | 0 |
| Both targets at a pixel | 6 (6) | 0 | 48 (48) | 0 |

Measured 40,303 / 506 / 55,460 signs, 637,190 / 8,472 / 1,069,179 pairs. Deliberately moving each kind across a name must fail both tests on the same pair. Rejected 4,176 / 50 / 4,502 borrowing calls and 4,205 / 66 / 4,510 other signs. No change of words.

The separate comparison with the archived drawing checker retained the exact findings for main and rare and rejected all 7,200 planted drawing faults. On generated pages the different routes added 260 individual findings and removed 233, including 150 added and 137 removed for arrows close to a head. These count the full messages, including measured distances. Four more signs reached beyond the bottom and one ceased to do so. See j9432 f36b62c7c for bottom sizing. The first prototype had instead added 6,903 arrow proximity warnings. The measured clearance and different route checks both matter. A separate browser check of actual head centres on this draw found 21 / 1 / 86 blocked, still to deal with.

## 02:38 UTC · 58 · Give each use of one spelling the ink of its own column

A cycle of twelve colours allowed the `x` still on loan and the new `x` in `drop(x)` to look identical. The label in the header can have a subscript that the source has no room for. A field name in source can also be shorter than its column label. The old checks compared identities, spellings and theme contrast separately. This affects captures, a loop body (`shared_iter_loop_1081` L45), and `try_beside_closure` L3. It does not make all of these programs examples of a shadowed move.

Allocate the colours for both panels at once. Reserve every displayed spelling for each column, including its uses in the source. Keep the ordinary colour when free, otherwise prefer a free one that has not been used recently. For more than twelve bindings mix another cycle with the theme's foreground. Scope changes to the two SVG roots of the figure. The hash that connects the words, dots and strokes stays unchanged. See `controls/labels.rs` for a long chain of shadowing and for both an outstanding loan and a legal move of the same name.

`colours` compared 14,439 / 603 / 33,967 pairs of headers and 18,585 / 621 / 38,546 pairs sharing a token in the source. “One row” refers to the actual header baselines. Count a conflicting pair of columns once per kind. Pages in parentheses can overlap.

| Same spelling and fill | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Header, one row | 31 (28) | 0 | 93 (64) | 0 |
| Header, different rows | 857 (255) | 27 (6) | 338 (329) | 0 |
| Source, one row | 46 (39) | 0 | 166 (102) | 0 |
| Source, different rows | 1,024 (309) | 27 (6) | 354 (342) | 0 |

`themes` compared every token with its column in light, coal, rust, navy and ayu, 401,530 / 6,020 / 802,925 observations, and exercised 5,555 / 170 / 2,605 overrides against another inline SVG. No conflicting fill, lost link or leak into another figure. Rejected 1,499 / 33 / 4,510 recoloured headers, 2,029 / 37 / 4,510 recoloured tokens and 4,700 / 72 / 4,510 broken links. All words unchanged. These checks measure equality of the rendered CSS colours. They cannot establish perceptual distance for every reader.

## 02:25 UTC · 43 · Keep the source visible during the hover

`placeTooltip` chose a side using only the window and the pointer. The 16px gap from the pointer can meet a number 14px below the baseline when the dot is already 5px above that baseline. The text and piece checks ran independently. This also affects an unnumbered span, for example `learner__strings_trim_shadow` L3, and keys 3 and 4 of `repoint_occurrences` L7.

The viewer now measures the highlighted rows and their annotations in viewport coordinates, including the origin of an embedded SVG. When the usual flips would cover them it finds the nearest place clear of the source rows and the pointer. If the whole row won't fit, try protecting just the annotated spans. If *neither* fits in a very small window, the box keeps its ordinary clamped position. No such overlap was seen in the measured windows.

`tooltip` found a pointer position by hit testing for every trigger, then invoked the shipping handlers at that point and on the accessible sides of dots. It compared the displayed box with actual character extents, stroke edges and number rectangles after movement. These counts are affected marks, once per kind, with pages in parentheses. The input to this change already has the number positions from 51.

| Obscured | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Source character | 915 (668) | 28 (6) | 30 (27) | 0 |
| Underline | 706 (545) | 25 (5) | 0 | 0 |
| Key | 694 (507) | 6 (5) | 8 (7) | 0 |

The unmodified viewer had 670 / 6 / 7 obstructed keys and 681 / 25 / 0 obstructed underlines. After both changes 326,437 / 5,260 / 484,210 reachable triggers at 773,109 / 12,628 / 1,046,738 positions. All three planted obstructions rejected, 4,706 / 73 / 4,510 times each for text and stroke, 3,687 / 62 / 4,510 for a number. No missing highlights, clipping or changes of words. The existing `hover_pieces.mjs` check also tests annotation visibility. All 3,390 hovers on 39 focused pages passed in each of the inline, wrapper and object modes. The 7,966 sampled positions passed at 85%, 100% and 125%.
With `RV_DENSE=1` this also covers every reachable integer position across the focused dots, 110,092 positions in all including the other marks. No obstructions.

## 02:13 UTC · 55 · The heading belongs to the same loop as the marked brace

`headings` reads the actual bold heading, finds the numbered piece of the corresponding item, and requires its live underline at the measured closing character. Follow the item through the recorded sentences to the compiler decisions. A loop ending on that row *and* at that byte must support the printed heading. Translate file rows to displayed rows before comparing. An earlier check repeated the writer's test that the decision lies within the whole operation. That can pick a completed inner loop. A comparison by row alone can also confuse an inner brace with an outer one when a hidden line shifts the display.

3,205 / 7 / 811 marks with loop headings. 772 / 2 / 459 item pieces marking a loop's closing brace. On 65 (44) / 0 / 0 marks a different loop supplies “After the last pass”. Another 17 / 0 / 83 brace pieces have no corresponding loop end in that item's evidence. Those do not imply a wrong introduction. Exchanging “On each pass” and “After the last pass” on a correctly paired item was caught on 444 / 1 / 375 pages.

**Upstream, still open.** The outer drop and its position are correct. The decision supplying the heading has already been chosen when the page receives it. See [the core handoff](for-the-core.md) for witnesses and locations. This check intentionally reports those cases on the original wording.

## 02:04 UTC · 51 · A number stays on its own range

The viewer put every underline four pixels below its baseline, then moved coincident numbers right by nine pixels or more. A longer range could erase the end of a short one. In `controls/ranges.rs` this can give a capture's number to the adjacent operator. The same conflict happens with the destination, assignment and whole statement in a replacement. `hover_pieces.mjs` checked the correct endpoints separately, then only the left bound of the number.

The viewer now lays out each code row together. Intersecting ranges have separate strokes. Short spans reserve their numbers first. Larger ranges prefer a part left free by shorter ones. Measure the numbers in the browser, fitting multi-digit numbers when necessary. A first trial extending a number downwards touched the next code row on 26 of the focused marks. At 85% zoom the rounded font descent box still touched the next row on 52 focused marks. Set the baseline using the measured descent and the top of the following visible text. The number's advance and its painted width can differ. Set textLength from the measured advance after allocating enough room for the width. This removes a residual one-third pixel overhang on 53 generated pages. See controls/many.rs for 12 one-character inputs on the same row. The 39 focused pages pass at 70%, 85%, 100%, 125%, 150% and 200%.

`keys` measured 32,750 / 690 / 174,069 keys and 33,635 / 887 / 177,181 underlines on 14,354 / 283 / 59,919 numbered marks. For each number require its whole width within its first range, verify the exact text endpoints using the measured characters and check for other keys, code and overprinted ranges. Counts below are marks, with affected pages in parentheses.

| Violation | Main before | Rare before | Generated before | After on all three |
|---|---:|---:|---:|---:|
| Number past the end | 206 (134) | 4 (2) | 4 (4) | 0 |
| Any part beyond the range | 206 (134) | 4 (2) | 58 (58) | 0 |
| Coincident strokes over shared characters | 7,041 (2,642) | 155 (50) | 7,946 (3,827) | 0 |
| Key on code or another key | 0 | 0 | 0 | 0 |

Planted in Chromium and rejected after the change, once per eligible page, 3,687 / 62 / 4,510 numbers translated past their range and 2,788 / 51 / 3,904 pairs forced onto one stroke. The fixed drawings still have the independent tooltip obstruction, now 694 / 6 / 8 keys and 706 / 25 / 0 underlines covered on at least one tested hover. The helper change uses the same SVGs. The word check on 344,926 / 5,739 / 543,227 timeline marks found no difference, rejecting 4,706 / 73 / 4,510 changed captions.

## 26 December 2026, 01:45 UTC

Base `ed226315b`. Compare the same 4,706 main, 73 rare and 4,510 accepted generated pages in that order. The baseline includes the one notice for a macro-written body. The generated manifest excluded the same 14 compiler refusals as the previous drawing. Measurements here concern the final SVGs in Chromium with the shipping viewer. Counts of affected pages for different observations can overlap.

## Method

The runner in this directory opens each pair in Chromium using `scripts/chromium.mjs`, loads `rustviz-lib/src/helpers.js`, waits for fonts, and sizes the viewport to at least 800 by 600 and at least the two requested SVG dimensions at scale 1. Chromium 159.0.8154.112 in the task environment. Each check reads the resulting page using the browser's coordinate system. Faults change the live document and must fail the same test on an originally passing observation. See [how to run](README.md). `words` compares the original source, labels and multiset of complete captions, including item order and headings on each mark. The two positions of a line (main and side) are equivalent for this comparison.
