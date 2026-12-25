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
