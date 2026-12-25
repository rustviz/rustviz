# Checking the combined work

The starting point for this round is `a83bc085b`. It includes the work through `e1b2b7e2e` on the same branch, the combined fixes in `cc420b831` and the test port. All are ancestors. The product is unchanged between the last two heads. I kept the port's outstanding failures. The [combination report](../combine-2/combine.md) identifies the tests and examples for review. Its counts come from the combining session.

I rebuilt the plugin and ran the three libraries here. [356 tests passed](baseline/libs.log) and three remained ignored. The single test in the separate process is already counted in its parent suite. All [73 additional programs](baseline/extra.json) drew. I reused the combining session's archived compiler data and SVGs as the baseline for the 4,706 main comparisons. [The input and XML check](baseline/main.json) recovered 4,705 pages and one notice. Both versions use the same pinned compiler.

The path can affect even compiler data. The two [first differences](baseline/paths.txt) were byte array lengths in `dbg!`. The directory names differed by one byte. I redrew `book/c5_12_dbg_macro` and `macro_dbg` with the unmodified baseline driver in the current worktree. The resulting comparison can require identical compiler data again, with only each input's actual path normalized by `mark_pairs.py`. The other 4,704 files retain their original source paths. The 535 changes in path spelling are counted separately.

## Questions for every repair

1. Which decision permitted the wrong claim? What information did the producer lack or discard?
2. Which independent check could have rejected it? What evidence did that check miss?
3. Where else does this decision appear? Count those uses on the preceding version and check the outcomes on both versions.

For example the [first scan of named lenders](baseline/operand-only.json) found 2,831 marks on 890 programs. They make 4,165 statements at individual intervals. For 584 lender and interval pairs the direct operand paths disagreed on whether the input reached the holder. For 163 the direct walk could not find a route at all. The latter group includes dependencies carried through writes to arguments. Neither number on its own measures false sentences.
