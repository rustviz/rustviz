# Replacing a Box

The old allocation can require a call even after its value has moved. [An empty Box](after/reset-1.png) now shows the assignment alone. [A conditional payload](after/reset-0.png) says “If b still owns a String, that is dropped here.” A complete Box still has the ordinary Box wording. [A surviving field](after/reset-2.png) is identified by name. [A remaining integer](after/reset-3.png) needs no drop. These are the decisions in notes 127 and 128.

## One decision per incoming value

Replacement uses the same evidence as scope exit for the contents of the Box. Rustc's method call remains in the checker table. When a struct or tuple is opened, a drop has to have its own instruction and surviving field on that entrance. A field with no independent uses has its statement on the written assignment. This includes an old field of an ordinary record. A statement conditional on the store uses the certainty of the value being destroyed.

[The replay](../../tools/box_replacements.py) matches each replacing method in the independent compiler dump with its original drop site, the normal store successor, exact receiver and payload. It follows initialization and moves in rustc's checked graph. Conditional statements require an actual instruction for the payload, a written fork and opposite states. [On 122 focused pages](after/focus/reset-proof.json), 19 were empty and nine conditional. Two partial replacements account for three allocation calls because one is nested. Their surviving fields are a String and a copyable integer respectively. The replay rejected 30 alterations. The [controls](after/examples/reset-proof.json) rejected 36 more.

[All 64 individual probes](reset-probes.json) in [whole](controls/reset.rs) and [partial](controls/remnants.rs) replacements agreed. Rustc accepted 24 and rejected 40 with E0382 at the inserted use and a second span at the move. Only metadata was emitted. [334 active unit tests](after/unit.log) passed with three ignored.

Two one-line returns have their scope item on the very same dot as the replacement. [The first check](trials/focus-first.json) objected to both triangles and to stores that also have field assignments. The updated proof requires the assignment at the compiler's whole destination and checks every remaining drop statement. The old-value claim is gone on both returns. A different scope instruction still gives them a hollow triangle. That further defect is tracked separately under note 130.

## Comparing every mark with 689fe81c7

[The main comparison](after/mark-pairs.json) drew 4,706 pages. Of 582,968 marks, 581,704 were identical and 1,172 paired marks changed. The [additional set](after/extra/mark-pairs.json) redrew 73 pages with all 9,055 marks unchanged.

Of the paired main changes, 46 dots changed their claims. Their other statements are intact. The remaining 1,126 pairs changed only column or cleanup numbers. Seventeen headers and their 50 strokes and 17 dots disappeared. Each was a column for a field used only by a replacing drop. All 17 sentences moved with their original reason, including seven conditional cases. They now share the store's dot in the right order. Eight field tokens in struct expressions lost their column association, and with it their colour. All eight still have the same extent. That accounts for 92 removed and eight added marks, leaving 582,884.

[The column check](../../tools/reset_columns.py) requires the original field claim, reason and hover sentence at the destination, the correct enclosing place and a real assignment at the normal successor of the replacing drop. It replays the field's checked paths. [Its initial report](trials/first-columns.json) flagged the colour changes and one assignment through a dereference. The latter has its own check for the exact dereferenced destination and the receipt on its base column.

[The strict change list](after/strict-changes.json) has 327,330 unchanged verdicts after pairing 36 renamed dots. Of the 38 confirmations lost with the field columns, 25 were value states, 11 possible-value states and two moved states. The 47 removed undecided replacement statements became 27. [Raw totals](after/truth-all.json) are 312,363 confirmed, 12,379 contradicted and 2,615 undecided. There are 904 unread fragments and one unchecked program, `no_crash/type_names_itself`. The review counts stayed at 10,590 after matching, 9,990 after the original instruction checks, [8,582 after six rules](after/review6.json) and [5,721 on 1,585 pages after nine](after/review9.json). The ninth run detected 27,084 planted changes.

## Reverse checks

The [original positive check](trials/focus-original-paths.json) compared the claim to the frequency of the method. It raised nine errors on conditional payloads and [five in the controls](trials/examples-original-paths.json). The method is unconditional in every one. The revised check requires that call, the missing and initialized payload in rustc, a distinct drop of the payload, and a replay with opposite states at the written fork. The [main check](after/drop-paths.json) finds 1,033 occurrences, down 20. The [extra set](after/extra/drop-paths.json) stays at 39. Neither reports an error.

[The reverse count](after/drop-census.json) fell from 13,021 to 12,998 of 14,001. [All 23 changes](after/reset-review.json) are traced. Of those, 21 were allocation calls. The nested replacement of `src` accounts for the other two. Its inner allocation is classified as missing through a reference, and its actual String drop is credited to the field but loses the additional credit for its enclosing allocations. [All 51 previously hidden stores](after/reset-review.json) and [two more on the extra set](after/extra/reset-review.json) passed the original instruction, source, claim and SVG check. The extra set stayed at 234 of 272. [The allocation reader](after/box-allocation.json) confirmed all 133 original allocation method calls and detected all 665 alterations.

## What moved on the drawings

The [two siblings](after/column-1.png) each point back to the whole assignment, and their statements come before the receipt. The [nested example](after/column-2.png) puts the surviving `p.z` on the assignment while `p.q` gets the new Box. Compare [before](trials/column-2.png).

Chromium found no mismatches on [10,071 focused targets](after/focus.browser.json), [455 control targets](after/examples.browser.json) or [4,212 targets on the 27 changed main pages](after/changed.browser.json). These sets overlap. The [neighbour comparison](after/neighbours.json) is identical at 583 main and 13 additional findings. Both damage tests passed.

[On all 27 changed pages](after/changed.geometry.json), drawing findings went from 818 to 779, and routing findings from 580 to 521. The readers still fail with findings. The two added drawing records are the old loose line and fork of `array` on lines 48–52 of `assignment_replacements_p4`. Their x coordinate changed from 419 to 338. The added route record in `box_rebox_contents_1423` follows the old dot under its new ID. The [122 focused pages](after/geometry.json) went from 2,198 to 2,197 and 929 to 927 findings. The readers detected all 519 drawing and 80 route alterations on each side. Controls went from 36 to 35 and 59 to 58.
