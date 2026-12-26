# Both temporary owners keep the borrow alive

On [two.rs](controls/two.rs) the checker records distinct loans into different owners, local 3 and local 8. The drawing discarded the second name because it printed like the first. Even the line builder then treated the two consecutive intervals as identical. The test that the listed holder could account for the borrow passed. It never checked the converse, whether each live holder was represented.

The list now uses the place keys. The checker numbers temporary roots that need their own lifetime in source order within a body. Each field uses that same name. The words for two implicit iterators on the same list include their printed row. The companion [groups.rs](controls/groups.rs) includes a named pair, three nested owners of the same type, one-line and disjoint lifetimes, different types, a join and nested loops.

[112 compiler trials](compiler.json) from [keeper_probes.py](../../tools/keeper_probes.py) put a read, a move or an exclusive borrow inside and after the inner block. Either owner suffices inside the block. After it, only the outer owner matters. Rustc refused 40 insertions with E0502 or E0505. There were no unexpected answers.

## What changed

[keeper_labels.py](../../tools/keeper_labels.py) counts every temporary header and every published lender list. It joins the loan and lender of each destructor obligation to every matching loan in the gap table. A holder whose receipt is still ahead cannot be required by name at an earlier gap. For each absence the check asks whether the compiler has a path from the issue through a store into the holder to the gap in the same traversal. It keeps the raw absences too.

| Set | Equal temporary headings | Gaps with an absent holder | Of those, possible earlier receipt | Planted missing names refused after |
|---|---:|---:|---:|---:|
| [4,706 main before](main/before.json) and [after](main/keeper-labels.json) | 163 groups on 129 pages to 0 | 20 to 19 | 1 to 0 | 295 |
| [73 extra before](extra/before.json) and [after](extra/keeper-labels.json) | 0 to 0 | 0 to 0 | 0 to 0 | 5 |
| [Three controls before](examples/before.json) and [after](examples/keeper-labels.json) | 5 to 0 | 13 to 0 | 13 to 0 | 56 |

The [19 other absences](main/cases.json.gz) are still flagged. Neither graph admits an intervening receipt. Two temporary mentions without a root heading and three same-lender, same-label groups of obligations on two pages remain in the broader count. The [first trial](main/first.json) made 44 lists on 18 pages read “the loop and the loop”. Those 44 are now distinguished. The count of lists rose from 10,721 to 10,736 as lines split. The new list for [straight_display_windows_1966](try-0.png) contains both temporaries. They come from *different* arms. Whether “may be borrowed by A and B” distinguishes that case clearly enough is still open.

The [full comparison](main/mark-pairs.json) starts before the adjacent-use change. It includes that change. New names also change element identifiers on both ends of arrows, so 2,042 unmatched new identifiers and 2,027 old ones do not mean that many new actions. Total marks rose from 582,264 to 582,279. After moving the loop wording into the words crate, [all 32,726 marks on 160 selected pages](focus/replay.json), [9,061 extra](extra/replay.json) and [587 controls](examples/replay.json) matched the full build exactly. The [main item audit](main/hover-links.json) found no errors.

The [373 passing library tests](test.log) include two corrected expectations. The two calls to `borrow_mut` make different guards with separate destructor entries. The assertions still require both identities and both drop rows. The two `String::new` calls supply different MIR locals. Both are now checked, including that the second loan can end before the call at the return in its other argument. Three tests remain ignored.

[Both loans](holders-0.png) · [the remaining loan](holders-1.png) · [two loops](holders-2.png) · [second RefMut](try-1.png) · [second String](try-2.png)
