# What can remain after either pattern succeeds?

In [pick](inputs/pick.rs), the successful patterns both take a Key. The closing brace drops one String. The `return` in the `else` drops the intact enum. The compiler emits code for both exits. RustViz couldn't draw this function or [known](inputs/known.rs) on either f1b6bf267 or 7eefce91f. See the original [failure](red.log), the MIR on either side of drop elaboration in `mir/`, and the regression under `tests/rare/enum_sibling_drops.rs`.

## The three decisions

* **Is this destructor possible?** `occurrences` discarded the discriminant proof if the same ladder also had a whole-enum instruction. That instruction was impossible on the exit through the brace. Rustc's move path for each String was still initialized. A query about a missing move path therefore couldn't explain the conditional action. The per-field proof now keeps the test that actually selects it.
* **What must the scope drop?** `common_fate` counted initialized fields without asking which variants can exist together. `hide::conditional_part` could then hide the only account of those fields. A single varying discriminant can identify mutually exclusive parts. Require each such part to be present under its tag and at most one per tag. The owner can promise one value only with evidence covering every arriving tag. `DropTypes` gives the existing drop sentence a nonempty choice of types in declaration order. A remaining possibility without full coverage has its own conditional statement. Named fields and multiple simultaneous drops keep their own proofs.
* **How certain is the triangle?** `Mark::drops` took the strongest consequence even across different written exits. On a shared dot a drop on one return can coincide in print with a move on another return. A guaranteed effect is enough within an exit. The notch needs a guarantee on every exit it represents. The bare end of storage supplies no drop outcome. A tick remains separate, and a replacement can itself justify the triangle.

## Where the old checks looked

Name agreement between one instruction and its caption misses a question about a group of instructions. Counting move paths assumes that a possible field of one variant can occur beside a field of another. Tests that remove one reported drop have nothing to remove in a program without a drawing. The reader saw no error in revision a's missing type when every surviving part was hidden. Its test of a guaranteed triangle with only conditional words found 12 discrepancies in b. On one row the whole-enum statement at the other exit masked the wrong triangle.

Before repair the 4,706 main inputs had 29,721 effects at 29,473 cleanup entrances. Of 208 entrances with a tag test, four had a whole instruction too. None of those four used individual parts on that exit. On 76 additional pages, 41 of 581 had a tag test and ten of those also had the whole instruction. Three used parts. Among 17,025 cleanup explanations of a scope exit on the main set, 1,359 were conditional, 128 for an individual part. These include cases where an Option can still be intact. See `before-enum-groups.json` and `before-joint-nouns.json`.

Of 31,170 main dots with scope ends or replacements, 307 had different exit records. There were 75 with different guarantees, 60 with explicit timing and 15 without. On ten of those 15 the only difference was an extra bare storage end for the same source piece. Another two had no explicit drop outcome at one of the two pieces. Three had evidence for both a move and a drop on different jumps. The extra set had 16 dots with distinct exits, 15 with different guarantees, 13 without explicit timing. See `before-exit-notches.json`. These counts measure candidates for review, including ticks.

## Reproduction

`variant_probes.py` makes 72 programs by varying the written choice, number of tags, remaining types and line breaks. It makes 234 copies with one use inserted. The first 72 surprising answers are kept in `first-uses.json.gz`. A new match against the partially moved enum also gets E0382. The compiler accepts reading the sibling within the original arm. With these predictions all 144 rejections and 90 acceptances agree, including exact diagnostic locations. No program ran.

`variant_endings.py` first follows the compiler's lowered normal edges for every tag. It requires one stable tested discriminant, no mutation or alias, and at most one surviving action per tag for this experiment. It then asks which individual types are possible and which guaranteed, and whether something is dropped on **all** the tags. It finds the claims by their instruction, checks their source bullets, and reads the SVG attribute and polygon independently. The first check expected independent conditional statements even where they failed to convey a joint guarantee. The `separate.json` files retain that comparison. The final test separately rejects missing or extra types, separate conditional statements in place of a joint guarantee, and incorrect triangles.

| Revision | Drawn | Right on this test |
|---|---:|---:|
| 7eefce91f | 24 | 0 |
| a, kept the discriminant | 72 | 24 |
| b, separate types | 72 | 36 |
| c, joint types and per-exit triangles | 72 | 72 |

The [one-row example](c/seen-1.png) also shows an independent remaining problem. Two mutually exclusive moves still read as certain in this drawing. The scope check makes no claim about the moves.

## Wider comparison

All 412 active library tests passed. The test runner ignored three subprocess helpers. All eight smaller controls and all five larger examples drew. The six and four previously drawable programs retained all 207 and 995 marks. The 24 previously drawable generated programs changed one dot each. The final check rejected 624 planted faults across the 72 generated pages. Reader V5 read 1,980 sentences on those pages without a finding. At the start it also had no findings on the 24 available pages with the wrong conditional noun.

Among 4,706 main inputs (4,705 ordinary pages and the existing macro notice), 582,094 of 582,151 marks were identical. Four changed the conditional subject to the actual surviving type. Sixteen put the scope before its field consequence. Thirty-seven now have hollow triangles. On 34 of these an early `?` drops a temporary and success moves it, explicitly distinguished by the words. This does not address missing marks or signs at `?`. Three dots in two programs have two different explicit jumps with no such prefix. [Both breaks on L11](c/mainmarks-1.png) show why the hollow triangle is right and why the unqualified words on one dot still need work. V5 rose from 142 to 145. On the 76 extra pages 9,597 of 9,602 marks were identical. The subject changed on one and four triangles became hollow. V5 rose from 12 to 16. All seven new findings concern these mixed exits. The counts of asserted drops, product checks and checks of paths specific to the borrow checker were unchanged. All 286,093 main captions retained links to their inputs.

`enum_groups.py`, `joint_nouns.py` and `exit_notches.py` reproduce the initial surveys on the saved page format. For the generated cases, run `variant_probes.py WORK`, draw `WORK/variants` with `pages.py --checks`, then run `variant_endings.py PAGES` on the resulting directory. The `--baseline` option reports failures without stopping comparisons. `mark-pairs` compares the full main and extra sets and the common pages of each smaller set. The `summary.json` files retain every undrawn case.
