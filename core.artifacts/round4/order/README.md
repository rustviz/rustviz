# What comes first on a dot

The [guarded arm](pictures/some.png) reads from the pattern to the guard to the arm body. The restriction of `s` at `s.len()` is certain on that piece. The move into `s` still has rustc's successful-guard point. The [chain](pictures/chain.png) has two loans of `v`. Each end now sits beside the corresponding loan, with `len` in between. A shared heading no longer pulls an exit ahead of a use in the [body of a loop](pictures/heading.png).

The comparison starts at 82c1cc783. There are 4,706 [main pages](main/summary.json) and 69 [rare ones](rare/summary.json). I generated both collections with `tools/pages.py --checks`, a metadata-only invocation of the plugin per source file. All 229 active [plugin](tests/rustviz-plugin.txt), 35 [page](tests/rustviz-page.txt) and 18 [wording](tests/rustviz-words.txt) tests passed. Three plugin tests are ignored in a normal run.

## The order check and its objections

[claim_order.py](../../tools/claim_order.py) compares the output claims and all raw marks. It asks whether the first end of a loan number appears before the first issue of that number on the same mark. It **still fails** on changed source coordinates and on nine loop events. Here are the raw counts, including those objections.

| Check | [Main](main/order.json) | [Rare](rare/order.json) |
|---|---:|---:|
| Captions checked | 444,987 | 5,837 |
| Reordered with the same members | 2,471 | 36 |
| Regrouped with the same evidence | 324 | 7 |
| Pages with different mark records | 1,153 | 16 |
| Issue and end together | 2,272 | 28 |
| End first, before | 936 | 13 |
| End first, after | 9 | 0 |
| Reservation and end together | 24 | 0 |
| Lost or added mark identities | 0 | 0 |
| Changed claims after expanding groups | 0 | 0 |

A list of loans and a list of names can each be right while two bullets name the wrong lenders. [end_groups.py](../../tools/end_groups.py) pairs them separately on each bullet. It recovers the exact subjects, last holder, kind of borrow, way and certainty from the underlying reason. The check covers [every main group](main/end-groups.json) and [every rare group](rare/end-groups.json), including claims carried in `also`. It exchanges distinct sets of lenders on a caption to test that each wrong group is detected.

### Which records changed

[order_evidence.py](../../tools/order_evidence.py) checks the differing records against rustc's points, source and branches. Only after a difference has a witness does the comparison allow that range and the entrance tag to change. This applies to every mark and to all the same records in the saved paths. It still requires equality of the whole remaining record, the source panel and the compiler data. The units here count occurrences, so one changed reason can be counted on both an arrow and a dot.

| Record | [Main](main/order-evidence.json) | [Rare](rare/order-evidence.json) |
|---|---:|---:|
| Marks checked | 583,107 | 7,415 |
| End at a binding | 936 | 18 |
| Operand of a borrowed argument | 2,620 | 20 |
| Matching restriction until drop | 25 | 0 |
| Written arm entrance | 1,484 | 25 |
| First statement of the arm | 1,012 | 3 |

The [main details](main/order-evidence.jsonl.gz) and [rare details](rare/order-evidence.jsonl.gz) include the program, mark or path, fact, both byte ranges, and supporting source ranges. For a [typed binding](pictures/typed.png) rustc can give the span of the declared type to a check **after** the initializer. The end gets the binding including the initializer, stopping before a possible `else`. A [borrow in an argument](pictures/argument.png) can already end during the evaluation of a later argument. The call sign names the function. The loan has its own operand. A [reservation](pictures/reservation.png) starts at the method, before the arguments. The [inner call](pictures/sign.png) finishes before the surrounding call.

### The loops

The nine remaining pairs are spread over `fubatch4_cond_assign_ref_loop_slant`, `identity_loop`, `proof_loop_exit`, `shapes/cr_o18_loop_later` and `shapes/str8_loop_repoint_bottom_read_top`. For each one the release edge is on **every** way from entry to issue. The check splits that edge with a new vertex, proves entry can reach it without issuing this loan, and proves that removing that vertex cuts off the issue. It also exhibits a way back from the issue to the release. The old restriction ends before the new one is made. The [loop picture](pictures/loop.png) and the graph leave a separate question about certainty. On the first visit the old loan need not have been made yet.

## What failed along the way

The [first trial](tests/c.txt) let a receipt precede the drop of the old value. Both existing replacement tests failed. They still check the same sentences in the same order. The focused set has 1,559 pages. Of 1,064 pairs, 499 originally put the end first.

- [Trial d](focused/d.json) still reversed 352 and all five reservations. [Trial e](focused/e.json) used the method name for reservations and left 343 ordinary pairs.
- [Trial f](focused/f.json) used the binding for the store or final check, leaving 19. [Trial g](focused/g.json) left six and [failed the shared-end test](tests/g.txt). The test requires the common restriction after the two alternatives.
- [Trial h](focused/h.json) preserved that restriction but collected two separate equal-looking ends across another action. [Trial i](focused/i.json) kept those separate. [Five pairs](focused/order-evidence.json) remained on two loops. The [initial range check](focused/unpaired.json) also reported changes to the continuing restriction. It now requires a matching loan, fact, point, sign and changed operand on the same mark.
- The [first larger pass](typed/order-evidence.json) found [three reversals](typed/flags.jsonl) in typed bindings. This led to the check for a declared type between the pattern and initializer. The [test for a chain](tests/i.txt) also needed the 2024 edition. [The helper](tests/corrected.txt) selects it for the new tests and keeps the existing 2021 runs.

## Looking at the page

Every tooltip was parsed against the approved forms, with extra prose rejected on all [326,749 main](main/hover-language.json) and [4,215 rare](rare/hover-language.json) triggers. The [source range check](main/pieces.json) counted 344,114 pieces on the main programs. No disjoint ranges appeared out of order. The [rare check](rare/pieces.json) counted 4,543. Nested ranges can start earlier and finish later.

Each of 22 fixtures passed in [inline SVG](browser/inline.json) and [object SVG](browser/objects.json) in Chromium. Each mode covered 2,651 triggers, 191 with numbered pieces. The [focused run](focused/68i-all-wrapper.json) raised a narrow header on an inner function and a covered arrow on eight movements from the same array. The [complete run](browser/wrapper.json) keeps its findings too.

Of 330,964 triggers on 4,775 pages in the complete wrapper run, one could not be reached in the browser check. This is the `a` to `x` arrow on line 8 of `rare/nested_guard_bindings`. The other movements from the same dot obscure it. The narrow header warning in the focused run did not recur. With the layout unchanged it is still worth checking at different zoom levels. The [argument picture](pictures/argument.png) also shows two endings of the temporary loan, one on return and one on completing the call. They still have the same printed words on distinct pieces.
