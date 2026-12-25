# When one branch moves the whole Box

The replacement can itself move to the caller. [On line 5](after/owner-0.png), the two operations have their own underlines. The last bullet tells why there is no drop. The old String moved on line 3 or the new Box moved on line 5. Either way no String remains at this return. Compare the [old triangle](before/owner-0.png) and [the other one-line return](after/owner-1.png).

A payload now has its own incoming move paths even if the allocation exists on only some of them. A move on every way must consume that payload. At least one move must take the payload directly. Otherwise the ordinary rules for moving the whole owner apply. A branch that still has the value needs a real payload drop and two opposite paths at a written decision. The stricter test for opening partly moved field drops is unchanged.

* [Two move lines at a closing brace](after/owner-2.png) replaced the same conditional claim.
* [The three-way match](after/owner-3.png) keeps the hollow triangle and names the String that can still drop. The other branches have an empty allocation or no allocation.
* The [all-mark comparison](after/mark-pairs.json) has four changed dots on three of 4,706 pages, 582,880 identical marks and no additions or removals. All 9,055 marks on 73 additional pages stayed identical.
* [Independent replay](../../tools/owner_exits.py) starts at the destructor call and uses the original move paths on both graphs. It checks the exact entrance at the two returns, distinguishes a never-initialized path from a move, and checks the claim, hover, and triangle. The [four main dots](after/owner-exits.json) and [four controls](controls/owner-exits.json) rejected all 27 alterations. Both match proofs include ordinary paths with opposite outcomes and the successors used by the checker, including imaginary edges.
* [The replacement check](after/reset-proof.json) now requires a separate, empty scope on the combined dots. All 19 empty, nine conditional and two partial replacements passed the stricter test. The contained allocation stays separate.
* Rustc agreed with [the 22 inserted uses](controls/owner-probes.json) of the Box and its payload in [the controls](controls/owners.rs) and both issue programs. The same file has three sibling probes for the [mixed enum](../owned-fields/mixed/README.md). The [unit run](after/tests.txt) passed 336 active tests, with three ignored.

The [raw strict check](after/truth-all.json) still has 312,363 confirmations, 12,379 contradictions and 2,615 undecided questions. The three new move explanations are unread `PartMoved` claims, bringing unread fragments from 904 to 907 on 511 pages. `no_crash/type_names_itself` remains unchecked.

[Pairing the three renamed dots](after/strict-changes.json) leaves 327,353 unchanged verdicts. Three undecided drops became unread moves and one confirmed conditional drop changed its noun. The matched and frozen reviews remain at 10,590 and 9,990. [Six rules](after/review6.json) leave 8,582 questions, [nine](after/review9.json) leave 5,721 on 1,585 pages. All 27,084 planted changes in the latter run were caught.

## Further checks on 8282a17ef

The [reverse count](after/drop-census.json) fell by three to 12,995 out of 14,001. The only new entries in [the list](after/main-drops.json.gz) compared to [the preceding build](before/main-drops.json.gz) are the Box calls at blocks 15, 19 and 19 for the empty scopes above. Additional programs remain at 233 out of 272. All [1,033 main](after/drop-paths.json) and [39 additional](after/extra/drop-paths.json) positive occurrences passed. The separate [allocation test](after/box-allocation.json) found 133 compiler calls and rejected 665 alterations.

[Cross-column findings](after/neighbours.json) stayed at 583 and 13. [Chromium](after/focus.browser.json) agreed on 10,071 targets in 122 programs and [179 control targets](after/examples.browser.json). The [geometry readers](after/geometry.json) kept 2,197 drawing and 927 routing findings on the focused set and 44 and 25 on the control. Both readers still fail with findings. The two damage tests and clippy passed.

The [additional controls](optional/missing.rs) found another distinction. In the first three functions the Box may never have been initialized. On the initialized path it has been emptied or moved. The [recorded page](optional/missing.json.gz) still suggests a possible Box drop. Neither a drop nor a move on every path is justified. The fourth function has a surviving second field on the initialized path. Its sibling and the whole Box currently get a conditional claim. Both problems remain open on this build.
