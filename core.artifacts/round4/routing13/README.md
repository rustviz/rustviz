# Checking the revised arrows

**Every listed element survived in all 24,310 drawings.** Both builds produced 2,831,601 indexed marks, including 387,028 arrows. The compiler records, claims and source annotations agreed for each program. [The geometry check](results.json) still objects on 2,774 pages, down from 20,125. None of the 127 Book pages has an arrow finding, down from 52.

The router places departures and arrivals sharing a dot together. It can allocate extra rows and try alternate bends. If none of the candidates clear all obstacles, it paints the path with the lowest measured cost. That last step matters to a reader. A difficult return can still be followed and its claim inspected.

I used the checker at `f0031ca7a` for both builds. The candidate is routing 13 from the coordinator, merged at its original base `49db3bcf1` and adapted for the new marks. The [earlier trial](../routing/README.md) timed out on 21 valid combinations and lost 428 arrows on the ones it finished. The revised version drew every accepted input, including `p_003589`, which previously stopped in the [intact field check](../intact/README.md).

## Which marks made it onto the page?

| Programs | Pages | Marks | Arrows | Taller | Shorter | Total height |
|:---|---:|---:|---:|---:|---:|---:|
| Main | 4,706 | 444,987 | 48,142 | 268 | 23 | +0.363% |
| Rare cases | 70 | 6,585 | 848 | 7 | 0 | +1.097% |
| Paired examples | 24 | 1,166 | 114 | 0 | 0 | +0.000% |
| Combinations | 4,510 | 640,318 | 126,563 | 1,611 | 747 | +2.050% |
| Generated programs | 15,000 | 1,738,545 | 211,361 | 577 | 36 | +0.508% |

The main set includes the 220 reader programs. The [compiler decisions](combinations-after/compiled.json) agree on all 4,524 combinations, with 14 refusals in both builds. The last row uses the first 15,000 programs accepted by rustc among seeds 1 through 17,007. I used the generator in the other session's reader check. Each block of 2,500 records the seeds, the generator and source hashes, and the compiler's refusals. Programs were compiled for metadata only.

[The comparison](../../tools/route_compare.py) checks every field of `checks`, all claims, both SVG panels' data attributes, and the text attached to labels. [A separate reader](../../tools/router/paint.py) compares the multiset of named elements in both panels with the list of marks. It checks the shaft and triangular head of each arrow, including their visibility in the group. Function signs must have text and call signs must resolve to a definition. This catches a shared omission in both layouts. Raw source tokens remain in the compiler record. Each drawing's count includes its code lines.

The independent reader detected 196,048 single removals, one per kind present per page, and 72,831 attempts to hide an arrow, its shaft or its head. The corresponding counts for the old layout were 196,048 and 72,831. The repository reader found all 2,109 planted changes in its selected scenes, up from 2,076 applicable changes. The damage tests include missing arrows and missing function signs.

## The geometry checks still fail

| Programs | Findings | Pages with findings | Reversals | Hops |
|:---|---:|---:|---:|---:|
| Main | 12,620 → 306 | 3,036 → 205 | 146 → 264 | 292 → 876 |
| Rare cases | 317 → 28 | 48 → 6 | 3 → 15 | 1 → 16 |
| Paired examples | 22 → 0 | 16 → 0 | 1 → 0 | 0 → 0 |
| Combinations | 58,549 → 4,092 | 4,510 → 1,421 | 110 → 2,224 | 863 → 1,217 |
| Generated programs | 71,734 → 1,602 | 12,515 → 1,142 | 2,199 → 1,035 | 2,207 → 2,358 |

A reversal means that part of the route doubles back. A hop is a small arc over an obstacle. The [test harness](../../tools/router/rules.rs) includes the arrow rules and the rule against omitted marks. I counted the arrow and omission checks separately from text and gap rules. Each old and new pair was checked with the same reader.

| Rule | Findings before | After | Pages before | After |
|:---|---:|---:|---:|---:|
| arrow-along-line | 2,909 | 515 | 1,978 | 489 |
| arrow-backtracks | 2,459 | 3,538 | 2,107 | 2,315 |
| arrow-bend-on-shaft | 5,182 | 397 | 2,747 | 259 |
| arrow-end-loose | 0 | 0 | 0 | 0 |
| arrow-heads-overlap | 2,196 | 97 | 1,498 | 65 |
| arrow-in-later-row | 0 | 0 | 0 | 0 |
| arrow-over-head | 32,495 | 846 | 10,221 | 323 |
| arrow-over-sign | 1,744 | 30 | 1,480 | 30 |
| arrow-short-end-piece | 67,344 | 166 | 17,538 | 163 |
| arrow-steep-at-dot | 5,745 | 68 | 3,747 | 68 |
| arrow-through-dot | 685 | 22 | 677 | 22 |
| arrow-too-close-to-mark | 4,939 | 67 | 2,070 | 63 |
| arrow-tour | 0 | 0 | 0 | 0 |
| arrows-on-one-shaft | 442 | 19 | 281 | 18 |
| arrows-read-as-one | 0 | 0 | 0 | 0 |
| arrows-too-close | 3,765 | 263 | 2,660 | 214 |
| borrow-unsaid | 0 | 0 | 0 | 0 |
| mark-omitted | 0 | 0 | 0 | 0 |
| move-unsaid | 0 | 0 | 0 | 0 |
| names-overlap | 331 | 0 | 288 | 0 |
| sign-covered | 12,952 | 0 | 6,695 | 0 |
| tick-in-the-way | 54 | 0 | 40 | 0 |

### Increases by set

| Programs | Rule | Findings before | After | Pages before | After |
|:---|---:|---:|---:|---:|---:|
| Main | `arrow-backtracks` | 146 | 264 | 125 | 186 |
| Rare cases | `arrow-backtracks` | 3 | 15 | 2 | 6 |
| Combinations | `arrow-backtracks` | 110 | 2,224 | 98 | 1,331 |
| Combinations | `arrow-through-dot` | 0 | 21 | 0 | 21 |
| Generated programs | `arrows-on-one-shaft` | 3 | 5 | 3 | 4 |

I kept the original 17 samples along a stroke alongside the finer scan. Both count toward `arrow-along-line`. [An independent measurement](../../tools/router/lengths.py) clips the shaft to a 3.5 px band around the disputed line. Of 21 main findings, 1 exceeded 14 px and 0 of those were also near parallel. The findings stay in the totals. I kept the checks of the same head, line state, pointer positions, and the clearance of function signs from dots. The new test counts extra copies as well as missing marks, including closure borders.

The original scene tests still cover five cases. The reversed arrow once bent at `(180,80)` and `(120,80)`. That route passes on its own. With the forward arrow present, the old head comes within 3.297266 px of its shaft, below the required 4.55 px. The regression checks that distance and the new 4.600283 px clearance. It checks the new bends at `(184.446,85.2)` and `(115.8,85.2)`.

## Looking at the drawings

[The browser pass](browser.json) checked 331,580 pointer targets on 4,776 main and rare pages. It recorded one failure. The pointer test could reach the bracket on `m` but could not reach the segment underneath at L43–44 in `edition2024__rv3_1969_00001`. The bracket slopes over almost the entire segment. The arrow change leaves that fault in place.

The screenshots pair the old and new timelines, with the full width and height above each. Several show a crop so the junction is readable.

- In [the Book's two shared borrows](pictures/nll.png), both returns still reach `s`, with more space between the heads. The column heights stay the same. See also [matching a reference](pictures/option.png), [the tuple index](pictures/tuple.png) and [a guarded move](pictures/guard.png).
- [Three returns](pictures/blocked.png) have room for separate heads at the cost of another 90 px. In [eight transfers from a dot](pictures/eight.png) I can now follow the four paths to `x` and four to `y`. Two function signs still sit very close to the paths. [The end of the seven-loan example](pictures/loans-end.png) and [the aggregate](pictures/aggregate-detail.png) show the bends around ordinary column marks.
- In [the adjacent closure example](pictures/adjacent.png), two returns to `x` still touch. In [the reverse turns](pictures/reversed.png) I have to trace several crossings near `best` even though the original group of close heads is clearer.
- [Combination 19](pictures/pair19-detail.png) has a short common segment at `picked₂`. The arrow from `g_in₂` runs along the departing arrow there. That defect escapes the checks. [Combination 25](pictures/double.png) still crowds the function signs. [Combination 66](pictures/dense.png) gains 780 px and still has overlapping strokes. See [the detail](pictures/many.png) and [another crowded example](pictures/several.png).

## Time

Each figure is the median of three measured compilations and drawings from [the alternating trials](time13.json) after one warm-up on each side. These were individual invocations including the compiler, proofs, serialization and drawing. Each repetition had to reproduce the claims and compiler records. The earlier timeouts were a reason to include `loans_many_in_one_variable`, `nested_guard_bindings` and the two slow seeds.

| Input | Before, ms | After, ms |
|:---|---:|---:|
| p_007316 | 242.48 | 2471.01 |
| combinations__src__c1935_triple_drop_borrow_let_else_same_variant | 400.14 | 2385.17 |
| combinations__src__c2619_triple_generic_if_let_same_variant | 375.81 | 2172.72 |
| combinations__src__c0066_pair_shared_ref_for_loop_guard_call | 210.12 | 1790.16 |
| combinations__src__c0993_triple_shared_ref_while_let_guard_call | 209.25 | 1702.89 |
| p_008839 | 229.7 | 1652.55 |
| aggregate_operand_loans_1657 | 240.66 | 1103.51 |
| no_crash__loans_many_in_one_variable | 531.78 | 546.21 |
| combinations__src__c0025_pair_owned_match_arm_same_variant | 80.28 | 480.95 |
| combinations__src__c0765_triple_array_while_let_same_variant | 119.64 | 471.97 |
| crash_hunt__src__ch_g233_arr_slice_guard_drop_outer_same_variant_oneline | 98.28 | 414.29 |
| combinations__src__c0019_pair_owned_if_let_same_variant | 102.73 | 321.88 |
| nested_guard_bindings | 71.7 | 143.73 |
| book__m_06_tuple_index | 54.35 | 57.73 |
| inline__scope_conditions_a_guard_can_leave_the_payload_in_place | 47.04 | 47.96 |

## Recheck the counts

Run from the repository root. The recount needs Python and the records here. The compressed arrow records keep all objections, the measured lengths retain their segments, and the compressed geometry records retain the counts and heights by program.

```sh
python3 -IB core.artifacts/tools/router/summary.py core.artifacts/round4/routing13 \
    main rare pairs combinations gen1 gen2 gen3 gen4 gen5 gen6
```

The raw pages for this comparison are in `RUNDIR/72/SET-before` and `SET-after`. To repeat it, draw the same sources with both plugin builds using `pages.py --checks`. Use `router/compare_inputs.py` on the combinations with refusals and `route_compare.py` on the accepted sets. Run `router/paint.py`, `router/check.py` and `router/lengths.py` for each side. The geometry reader exits with failure when it sees a defect. The recount checks the defect counts and independent omission checks, and leaves those failures visible.

## Repository tests at installation

All 18 words tests, 51 page tests and 232 active plugin tests passed. Three plugin tests were ignored. The rule names agree with the test list. The [full set of planted defects](damage.txt) is still red. The first run stopped on two programs with repeated headings. Copying a heading onto an identical one left the program unchanged. In that case I now give the pair a fresh common heading. The original duplicate still fails the rule. The check noticed all 100 planted duplicates, 104 omitted arrows and 94 omitted function signs.

The full run found only one program for deleting a dot at a join and none for the two checks that remove a transfer. It missed two of 108 removed line targets and all 108 dots with text removed. In particular, a zero for `move-unsaid` or `borrow-unsaid` above does not establish that the reader would detect either problem. The comparison against the planned marks and the SVG omissions test are independent of those two rules.
