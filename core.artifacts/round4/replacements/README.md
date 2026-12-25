# Replacement drops

## What was still missing at 935ed3667

The [original comparison](../reverse/README.md) left 63 replacements unexplained. I matched all 14,001 normal drop and Box destructor blocks again by input, body, block, instruction kind, source line and projected place. [Twelve of the 63](before/original.json) already have the right mark and sentence. In particular the first write on line 8 of [the two-write example](../../../rustviz-plugin/tests/rv3_1916_same_row_assignment.rs) can find the variable empty. At the second write the preceding assignment guarantees an old value. Their two bullets have different underlines.

**51 replacements on 37 main pages and two on two additional pages still have no mark.** All go through an unnamed address. The [main records](before/drop-census-records.json.gz) and [additional records](before/rare/drop-census-records.json.gz) include every normal drop, its block, the entrances and the marks found.

The [old census on the same 4,706 pages](before/legacy.json) recognized 11,825 explanations. It compared the current conditional-drop claim to an older form without a type. On the 73 additional pages it stopped on a proved intact field with variant-specific drop glue. The [updated census](../../tools/drop_census.py) requires the noun in the claim and in the bullet and checks the intact field against the separate move data and discriminant test. For an old value it also requires the right place, certainty, heading and exact source underline. A trial reading only the flat text mistook the separators between statements under a shared heading for missing words. A trial swapping certainty on a whole dot found the other write on the same row. Matching the bullet to the source bytes first catches that swap.

The [new reading](before/drop-census.json) recognizes 13,180 explanations on the unchanged main pages. It rejects deleting the claim, deleting the hover and changing the local for each. It also rejects a changed type, place or condition on the matched replacement bullets. The 239 other unexplained marks, six blocks covered on only some entrances, and 49 hidden conditional parts are separate from the 51 missing replacements. A scope-ending dot can have a field's explanation on another column. This count does not credit those by proximity. All [852 main](before/drop-paths.json) and [34 additional](before/rare/drop-paths.json) explicit destruction occurrences passed the independent check in the other direction.

## Strict comparison

Unmodified frozen judge from j7307-g1, using a private copy of its source-keyed compiler cache. Input is the saved 83e main set plus the separate 83e-extra set for drop checks. The [translation](before/translation.json) preserves the additional causes of shared claims. The judge could not check `no_crash/type_names_itself`. The repeat of every disputed verdict [agreed](before/trace-replay.json).

| Main pages at 935ed3667 | Questions | Programs |
| --- | ---: | ---: |
| [Confirmed](before/truth-all.json) | 312,339 | 4,705 |
| Undecided | 2,165 | 939 |
| Raw contradictions | 12,592 | 2,783 |
| Matched review | 10,803 | 2,355 |
| Frozen review | 10,203 | 2,206 |
| [Six rules](before/review6.json) | 8,668 | 1,996 |
| [Nine rules](before/review9.json) | 5,807 | 1,614 |

To repeat the drop counts, use `pages.py --checks` and run `python3 -IB core.artifacts/tools/drop_census.py PAGES` and `python3 -IB core.artifacts/tools/drop_paths.py PAGES` in one Steve allocation. The sources listed in `PAGES/sources.json` must be readable.

## Further controls

[Seven small inputs](controls/) exercise shadowed bindings and fields, closure captures, two identical subscripts on a row with a change of index between them, nested and destructuring assignments, a branch, a loop, two uses of `?`, references and boxes, and macros. Two cases put a comment in a subscript and comment delimiters inside a literal. The negative controls use `ManuallyDrop`, a plain struct, integers, a first initialization, and `mem::replace` returning its displaced value.

The saved 935ed3667 driver drew [all seven](before/controls/summary.json). Of [43 normal drops](before/controls/drop-census.json), seven had explanations, 35 replacements had none, and one hidden drop belongs to the iterator introduced by `for`. No control was run.

[Mark comparison](../../tools/mark_pairs.py) accepts two complete snapshots with the same program keys and source bytes. It checks the raw compiler evidence and each rendered mark, reason, claim and browser caption. It preserves both sides of every difference. A newly added action changes the ID of a dot. Such dots are paired only if body, row interval and primary place agree uniquely. Unlabelled code tokens are paired by body, row, token extent and primary place after subtracting exact matches. The [verdict comparison](../../tools/strict_changes.py) counts repetitions, including separate questions for each endpoint and each sign. It accounts for changed dot IDs using only those pairs. Neither comparison changes the judge.

## Giving the destination its name

All 51 missing main explanations and both additional ones now have a dot, an old-value sentence, an assignment and the right source bytes. That accounts for the original 63. See [a subscript](after/pic-0.png), [a function choosing a reference](after/pic-1.png), [two writes on one row](after/pic-2.png), [an early return](after/pic-3.png) and [a write through an element reference](after/pic-4.png).

The [checker](../../../rustviz-plugin/src/checker/source/destinations.rs) identifies the same place on both sides of a replacement in borrow-check MIR. The normal successor must write it. Both spans must match the left side in the enclosing HIR assignment. A hidden mutable address stays hidden. Its destination has the written name and the original projected MIR identity. The drop itself still comes from elaborated MIR. A projection can use its written base's column without making the whole base the object of the drop. When a call chooses an address, its destination gets a dot on a separate column without a made-up lifetime or a guess about which input was chosen.

[The reverse check](../../tools/replacements.py) follows each normal drop back to its replacement site, forward to its store, then checks the cleanup key, receipt, frequency, triangle, source bytes, column and any transfer into it. It follows single-definition temporaries, constructors and tuple projections. Three main inputs go through a constructor. For example, `String::from` supplies a field of `Some`. The destination receives an Option. The first trial attributed the whole Option to the String constructor and had six more contradictions. The checker now keeps the component when the constructed value is forwarded into such a destination.

| Set | Drops recognized before → after | Changed pages | Writes | Dots | On a base column | Separate | Arrows |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Main](after/replacements.json) | 13,180 → 13,231 of 14,001 | 37 | 51 | 48 | 36 | 15 | 50 |
| [Additional](after/rare/replacements.json) | 234 → 236 of 272 | 2 | 2 | 2 | 2 | 0 | 1 |
| [Controls](after/controls/replacements.json) | 7 → 42 of 43 | 6 | 35 | 31 | 31 | 4 | 35 |

Every other block kept its status. The three changes of supporting evidence in the main file are renamed dots, checked by [replaying the pairing](../../tools/replacement_review.py). The two receipts without an arrow come from `maybe()?` on success and the constant `None`. In the opposite direction [903 main](after/drop-paths.json), [36 additional](after/rare/drop-paths.json) and [35 control](after/controls/drop-paths.json) destruction occurrences passed. The [main](after/replacement-probes.json) and [control](after/controls/replacement-probes.json) tests with [one extra read](../../tools/replacement_probes.py) accepted 26 and 32 reads before the assignment and rejected the same reads afterwards with E0382 pointing to the movement. One unnamed temporary in each set has no binding to read. All compiles used metadata only.

## Comparing all marks

| Set | Before | Identical | Changed metadata only | Changed reasons | Added | Removed | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [Main](after/mark-pairs.json) | 582,739 | 582,221 | 461 | 57 | 103 | 0 | 582,842 |
| [Additional](after/rare/mark-pairs.json) | 9,051 | 9,016 | 33 | 2 | 2 | 0 | 9,053 |
| [Controls](after/controls/mark-pairs.json) | 992 | 656 | 277 | 59 | 45 | 0 | 1,037 |

The [reason comparison](../../tools/replacement_marks.py) checks every changed record, including [both sides of changes](after/mark-pairs.jsonl.gz). In the [main set](after/replacement-marks.json), 33 existing dots gain receipts and drops. Another 24 dots give a destination to a previously anonymous transfer. One of those had two arms with different destinations. The additions are 50 arrows, 23 function signs, 15 headers and 15 dots. No unrelated reason changed in any of the three sets. The [other pages](after/rare/replacement-marks.json) and [controls](after/controls/replacement-marks.json) have their own comparisons. The compiler data matched after normalizing paths.

## Frozen judge after the change

| Main set | Questions | Programs | Change in questions |
| --- | ---: | ---: | ---: |
| [Confirmed](after/truth-all.json) | 312,317 | 4,705 | −22 |
| Undecided | 2,351 | 975 | +186 |
| Raw contradictions | 12,604 | 2,783 | +12 |
| Matched review | 10,815 | 2,355 | +12 |
| Frozen review | 10,215 | 2,206 | +12 |
| [Six rules](after/review6.json) | 8,680 | 1,996 | +12 |
| [Nine rules](after/review9.json) | 5,819 | 1,614 | +12 |

[327,071 verdicts](after/strict-changes.json) match after pairing. Of the changes, 25 confirmations went away and three arrived. The judge left 51 old-value and 135 transfer questions undecided in addition to its earlier cases. The same program remains unchecked, 842 questions unread, and [the replay](after/trace-replay.json) agrees. All 27,719 deliberate changes in the ninth review were detected.

Each of the [12 additional contradictions](after/strict-changes.jsonl.gz) is one of three marks for four assignments. [The join](after/replacement-review.json) keeps all 201 new verdicts, their marks and the compiler blocks that account for them. On a dot with several matching causes the file retains all candidates. These objections stay in the totals.

- In `get_mut_write_861`, `place_without_column` and `learner/rc_weak_parent`, the judge sees no write to the expression. The raw call result reaches an assignment of String, String and Weak respectively, through the very address that had a drop.
- In `inline/arm_occurrences_temporary_end_follows_success`, the judge takes the caller's argument on line 3 for the result on line 7. The trace on line 7 constructs `Some(String::from("reset"))` and writes that Option through the mutable borrow.

## Remaining drawing findings

All 4,706 main, 73 additional and seven control pages drew. The library tests passed 245 plugin, 55 page and 19 words tests, with three plugin tests ignored. Both drawing damage tests passed. Chromium checked [3,121 groups on 39 changed programs](after/focus.browser.json) and [725 on the controls](after/examples.browser.json) with no mismatch. The [comparison across columns](after/neighbours.json) has the same 598 main and 13 additional findings, including 16 current reports of a silent lender on 14 main pages.

The [drawing rules](after/geometry.json) still find problems. On the 39 pages, 15 new expression headers have no text. Saying the learner could move a non-Copy value through that reference would be wrong. Three arrows double back. One arrow on `edition2024__rv3_1969_00002` runs six pixels from the center of a dot on the preceding row, triggering two rules. Reports of a broken way fell by four. The controls add four silent headers, two backtracks and one repeated expression label, and lose one report of an unexplained move. The two uses of `get_mut` have different identities and the same spelling. No arrow or sign was omitted. The two rule sets and all raw issues are saved for both versions.

To repeat the comparison, run [mark_pairs.py](../../tools/mark_pairs.py) and [replacements.py](../../tools/replacements.py) with the before folder, after folder and output folder after the two censuses. Run [replacement_marks.py](../../tools/replacement_marks.py) on that output. With the verdict differences available, [replacement_review.py](../../tools/replacement_review.py) can also be run directly on this directory's `after` folder.

## Moving through an unnamed reference

[The move check](../../tools/indirect_moves.py) takes each replacement with a separate expression column and binds the exact left side by value in place of the assignment. It keeps the surrounding program and checks the primary error span against the operand's byte range. The compiler rejected [all 19 moves](after/indirect-moves.json) with E0507. Twelve main cases and four controls move through mutable references. The other three main cases move through a `RefMut` guard. This supports the existing header wording about moving out through a reference. The test asks for metadata only.

Run the check on the main and control directories containing `replacements.json` and `sources.json`, then give a new output directory as the last argument. Use the same nightly toolchain and set `TC` and `STEVEDORE_THREADS` as for the draw.

## Explaining the destination header

[The call that chooses either argument](headers/header-2.png) has its own expression column. Its header says “choose(c, d, yes).1 can’t be moved out through choose(c, d, yes).” The underline ends at the last character of the destination. Neither argument is singled out. Other examples include [a method result](headers/header-0.png), [a dereference](headers/header-1.png), [a question mark](headers/header-3.png), [a RefMut guard](headers/header-4.png), [a conditional expression](headers/control-0.png) and [a literal containing punctuation and tags](headers/control-3.png).

When resolving the left side of a replacement, the checker records which expression provided the mutable address. The destination includes subsequent field projections. The reference does not. The drawing uses the existing declaration rule for non-Copy values behind a reference. This applies to destinations with their own expression column. It leaves the substitution of an indexed write into its base column untouched.

[Every changed header](headers/indirect-headers.json) matches the original compiler place, body, column and byte interval. [The independent check](../../tools/indirect_headers.py) also requires an [E0507 diagnostic](after/indirect-moves.json) on that exact operand, and checks the printed sentence and its source underline. It rejected all 75 main alterations and [20 control alterations](headers/examples/indirect-headers.json). Two controls share the spelling `*v.get_mut(i).unwrap()` and keep distinct places and underlines on [line 14](headers/control-2.png) and [line 15](headers/control-1.png). The names alone still look alike.

[All 4,706 main programs](headers/mark-pairs.json) drew. Only 15 of 582,968 marks changed. Each had an empty header. All 9,055 marks on [73 additional programs](headers/extra/mark-pairs.json) stayed identical. Four of 1,037 marks changed on [the seven controls](headers/examples/mark-pairs.json). There were no other changes to marks, source panels, heights or raw compiler records.

[The drawing checks](headers/geometry.json) still report problems. The 39 focused programs went from 263 findings to 248, the controls from 42 to 38. All 19 missing texts were resolved with no additions. Route findings stayed at 193 and 77, including the crowded arrows described above. Both independent damage tests passed. Chromium checked [2,824 hover groups](headers/focus.browser.json) and [628 control groups](headers/examples.browser.json) with no mismatches. All 332 active unit tests passed with three ignored.

The [translation](headers/translation.json) has 3,063 declaration claims, up by 15. The [327,404 strict verdicts](headers/strict-changes.json) are identical. The unchanged raw counts are 312,401 confirmed on 4,705 programs, 12,510 contradicted on 2,751, 2,493 undecided on 1,014 and 904 unread on 510. One program, `no_crash/type_names_itself`, remains unchecked. The matched review has 10,721 objections on 2,322 programs, the frozen review 10,121 on 2,169, the [six-rule review](headers/review6.json) 8,713 on 2,002 and the [ninth review](headers/review9.json) 5,852 on 1,618. The latter detected all 27,084 planted errors.

[Neighbour findings](headers/neighbours.json) remained identical, 583 main and 13 extra. The reverse drop count stayed at 13,096 of 14,001 and 236 of 272. The [905 main](headers/drop-paths.json) and [36 extra](headers/extra/drop-paths.json) occurrence checks found no error. The iteration lints passed.
