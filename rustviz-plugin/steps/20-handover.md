# Checking the joined list lesson

I expected every earlier drawing to survive and the page check
to refuse each damaged example. I ran the local plugin at
`a45487bcb` with `RV3_ORACLE=1` and
`cargo test --locked -p rustviz-lib --no-fail-fast`.
The compiler was nightly-2026-05-01, edition 2024.

All 64 library tests passed.

| Suite | Pages checked | Bodies | Drawn | Hovers | Compiler edits |
|---|---:|---:|---:|---:|---:|
| Book | 127 | 169 | 65 | 1,433 | 733 |
| Borrow | 10 | 14 | 8 | 138 | 86 |
| Embedded | 16 | 32 | 5 | 27 | 0 |
| Corpus | 1,818 | 6,081 | 1,522 | 30,360 | 19,292 |
| Controls | 446 | 1,735 | 1,565 | 43,320 | 29,901 |
| Issues | 276 | 347 | 53 | 1,660 | 942 |
| Total | 2,693 | 8,378 | 3,218 | 76,938 | 50,954 |

A passing page accounts for every function, including omissions.
The last column counts comparisons at visible breaks, with one
insertion per edited program. The test cache reuses diagnostics
for identical source and compiler. These examples are compiled
without executing them. Suites can share examples.

Separately I compared drawings with each parent by file and
function. The join kept every earlier drawing on the lesson
pages, the [Book](20-book.md) and the 2,094 other fixtures.
It drew 2,098 lesson functions, 65 Book functions and 1,575 in
the other fixtures. These comparisons test this collection.

## What the first run caught

The page reported an operator without a completion in
[main](../tests/dead_loan_call_write_1452.rs) and
[via_branch](../tests/operator_result_destination_1351.rs).
Rustc puts `+=` and `+` only in the respective arms that use them.
Check the completion on exactly those visits. The library’s
SVG test also missed links when a whole value kept a borrow.
Four controls still expected omissions. They now require the
newly drawn functions by name.

In [into_call](../tests/box_holds_mut_ref_1282.rs) the page
says k6 moved into take_box. Try `let _ = &k6;` after the print.
Rustc reports the move (E0382) **and** a conflict at the print
(E0502). The added use needs the old loan of s6 again. Check
the move and the spans connecting the loan to the new use.

In a separate copy, the unchanged page passed. The page check
refused all seven single changes. I changed which path a sentence
named, removed a link to a use, removed one return, changed the
owner and kind of a returned reference separately, changed
“keeps” to “releases”, and added one to the length. This tests
those changes. It gives no guarantee about every possible edit.

## What to try hardest

In [take_one](20/lists.rs) put `let second = b;` just before
the print of last, then try it just after. Only the second works.
The later push ties b to the same element lifetime as the
earlier pop. An arrow claiming last contains a reference to b
would be false.
In show_list follow red and blue separately. Both loans end at
the print on one path and at the entrance to the other path.

## Where to resume

Use the common table of expression positions for total_score
and last_seat in the [fixed sample](20/third_week.rs).
Rustc accepts `twice(v[0], { v.push(4); v[0] })` for a mutable
vector of integers and two integer parameters. The first
Index call supplies a private address. Rustc copies through
it before push. That ends the borrow. The number reaches twice.
In `println!("{}", v[0])` the formatter borrows instead.
Use the instruction that consumes the address to tell them apart.

With multiple sources, try [earlier_book](20/a_choice_of_titles.rs).
Only the path that pushes needs a return for blue. Both paths
need the return for red. This example is still
[outside](20-joined.md#what-crosses-the-fork).
