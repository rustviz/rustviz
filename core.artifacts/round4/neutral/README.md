# When only the presentation should change

Changing the width of the same Rust code changed the balance of certain and possible sentences in **796 of 9,495** usable pairs on 57d. These include 78 pairs with a change on a call or its symbol and 46 with a change about a result to the caller. A small example is `1804_or_pattern_sibling_bindings`. The arrow says “t.1 moves to x.” at one width and “t.1 may move to x.” at the other. The next step is to decide each occurrence on the paths of the written operation before placing it on a row.

The [release driver](driver.json) from c55f9cd9 drew all 4,706 written inputs and 5,000 generated inputs. The generator tried 6,250 seeds. The [independent script](../../reader-check/v4/invariance.py) and its dependencies have [these exact hashes](tools.json). Its raw results are below. A flag asks for review. For instance a wider line can leave no room to draw the intermediate state of a binding. Some transformations can change the program.

| Change | Pass | Flag | No candidate | No second page |
|---|---:|---:|---:|---:|
| [Blanks, comments](prop3w1.json.gz) | 9,669 | 37 | 0 | 0 |
| [Narrow, wide](prop3w1.json.gz) | 6,716 | 2,779 | 210 | 1 |
| [Exchange alternatives](prop4w1.json.gz) | 22 | 1,898 | 7,786 | 0 |
| [Same exchange, second comparison](prop4w2.json.gz) | 1,123 | 797 | 7,786 | 0 |
| [Different spellings](prop5w1.json.gz) | 4,841 | 95 | 1,807 | 2,963 |

The second exchange pass is the reader's `--wording 2`. It allows a different arrangement of the columns on branches. All 1,920 transformed sources and timeline panels match the first pass byte for byte. The 22 passes stayed passes, 1,101 flags became passes, 797 stayed flags. Keep both readings.

## Errors and sensitivity of the check

[Plain rustc rechecked all 2,964 failures](exceptions.jsonl.gz) in the same editions. It refused 2,755 attempts to change method notation, 204 compound assignments, three `if let` conversions and one additional block. **One actual failure to draw** was hidden by the category `trans_compile_err`. Rustc accepts the narrow `shapes/v13_s10_guard_borrow_binding`. RustViz reaches a failed lookup in `drawing/ways.rs` while trying to find a choice to justify an uncertain event. [The input, stderr and all 27 control verdicts](exceptions.json) record the distinction.

The reader detected 25 planted changes. The two misses are in the spelling comparison on `advanced_deref`. One inserted “x is dropped.” into the header of an i32. The other is called `missing_drop` in the test. The mutator found no drop and removed the acquisition dot for that i32. The recorded XML attributes show the actual deletions. Neither affects this rule's selected move, loan, drop and duration facts.

## What the first failure conceals

[The first cause per failed comparison](counts.json) can hide simultaneous changes. Among the 2,779 width flags there are 1,766 reported first as a line state, 489 as a bracket state, 185 as sentences on dots, 131 as calls, 125 as a loop header, 45 as arrows, 23 as a last-use date, 11 as columns and four as events or drops. [Comparing all aspects](width-counts.json) instead finds 2,501 involving states, 837 involving sentences on dots, 346 involving arrows, 264 involving calls, 90 involving events and 11 involving columns. Only the states differ on 1,729.

[An additional comparison](extra-pairs.json) checks every usable pair. For each body, mark kind, two parties, wording family and set of non-line fields, count the plain and the possible form separately. Count a certainty change when one rises and the other falls. It can include repeated events with the same names on different paths. This measurement makes no assumption that a spelling change or branch exchange preserved every referent. [The per-program records](extra-pairs.jsonl.gz) retain the two sets of sentences and the original verdict. The tests keep their own counts.

| Usable pairs | Change in event counts or certainty | Opposite change in certainty | Of these in written inputs | Of these on passes |
|---|---:|---:|---:|---:|
| 9,495 widths | 938 | 796 | 288 | 18 |
| 1,920 exchanges | 216 | 54 | 48 | 0 |
| 4,936 spellings | 3,224 | 35 | 35 | 20 |

The two rightmost columns refer to all certainty changes, independently. A different method notation can also change the callee's spelling. The 35 changes in certainty warrant a closer look irrespective of the 95 original spelling flags.

[Grouping the written inputs by operation and column](operations/operation-groups.json) puts 7,097 groups on several rows in 2,852 programs. It finds 83 repeated result groups in 81 programs. Of these, 62 occur exactly once on every exit, 11 on one row and 51 on several. The other 21 have paths with no such occurrence. The check caught 153 deliberate omissions and duplications. On the [short-circuit pair](operations/pairs/operation-groups.json) both widths have one result on each exit. The two result instructions alone are insufficient evidence for two statements to the caller.

[Actual tooltip usage](wordings-on-svg.json) covers 73 out of 77 forms on 4,706 written and 58 additional programs. Forms 7.5, 16.2, 20.1 and 22.1 have no example here. This is the baseline before the new wording decisions.

## Outside test

The [release check](release/summary.md) drew 13,930 of 13,934 accepted programs. The four remaining programs hit the existing size limit. [Every file status](release/compare.json) agrees with 54h. Of 26,009 tested inputs, 12,065 were rejected and ten caused a compiler failure. Repeating the 14 exceptions reproduced all ten compiler failures and all four limits. The repeat command exits 1 because the no-crash runner counts an exceeded limit as undrawn. The separate construct counter could not process one accepted file, unchanged from 54h.

## Reproducing these numbers

Use a fresh `CACHE` and `OUT`, the pinned compiler, `DRIVER` pointing to the release binary, `WRITTEN` and `RARE` pointing to the 57d page archives, and `RUNDIR` with a `trash` directory. Run in one Steve allocation. The recorder retains the raw verdicts, saves the transformed pages and moves unused generated candidates into the trash directory.

```bash
export OTHER="$PWD/core.artifacts/reader-check/v4"
export RV_SOURCE_MAP="$WRITTEN/sources.json"
tool=core.artifacts/tools
args=(--driver "$DRIVER" --jobs "$STEVEDORE_THREADS" --cache-dir "$CACHE")
python3 -IB "$tool/record_neutral.py" "${args[@]}" --build-cache
for p in 3 4 5
do
    python3 -IB "$tool/record_neutral.py" "${args[@]}" --prop "$p"
done
python3 -IB "$tool/record_neutral.py" "${args[@]}" --prop 4 --wording 2
python3 -IB "$tool/neutral_causes.py" "$CACHE" "$OUT"
python3 -IB "$tool/neutral_audit.py" "$CACHE" "$OUT"
python3 -IB "$tool/neutral_exceptions.py" "$CACHE" "$OUT"
python3 -IB "$tool/operation_groups.py" "$WRITTEN" "$OUT/operations" "$RARE" "$OUT/operations/rare" "$PAIRS" "$OUT/operations/pairs"
python3 -IB "$tool/used_wordings.py" "$OUT" "$WRITTEN" "$RARE"
```

`PAIRS` holds the 24 paired examples. The run used the 49b written source manifest as supplied by the independent reader. The written programs were unchanged on 57d. For the outside check, use [the repository runner](../../../scripts/no_crash/full.sh) followed by another pass on the exceptions and [compare the two tables](../../tools/outside_again.py).
