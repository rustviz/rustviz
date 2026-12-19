## CP44 • completed 400 + 100 draw and comparison, 2026-12-18 13:01 UTC

**The main gaps in open rows are mixed paths, loan identity, and the owner of a value between expressions.** R means I found the exact effect already stated in both reachable styles. S includes incomplete, misleading or ambiguous wording. I denotes probable internal bookkeeping still counted open. C is a proposed match to an existing exception. These judgments change no ledger statuses.

| Open events sampled uniformly without replacement | R | S | I | C |
|---|---|---|---|---|
| Corpus, 400 of 36,878 | 337, 84.25% [80.36,87.49] | 50, 12.50% [9.61,16.10] | 6, 1.50% [0.69,3.23] | 7, 1.75% [0.85,3.57] |
| Combinations, 100 of 3,927 | 86, 86% [77.86,91.47] | 11, 11% [6.25,18.63] | 2, 2% [0.55,7.00] | 1, 1% [0.18,5.45] |

Wilson 95% by grade, via python3 sweep-stats.py "$R/side/03" cp44-final.tsv, big/cp44-final-stats. The sampling frame was b54, seeds 9704401/9704402 as below. No inference about the whole corpus from the unmatched sample. CP44 v41 is the frozen draw, so C056, for example, still counts S in this sample despite the CP46 fix.

### Every disagreement

cp44-hand.tsv is my first pass. cp44-other.tsv is the independent reading by Sonnet j1019. I finished my 500 before opening its files. This was only partly blind. Inbox 21 disclosed totals and some judgments after C200, including C202, C229, C275, C279, C300, C373, C375 and X055. Inbox 24 came after my 500. To reproduce the comparison in the original run, use JOBS=2 python3 pair-sweep.py v41 "$R/side/03/draw.jsonl", see big/cp44-pair.stats and cp44-pair.tsv. This reopens both panels, checks rustc event identity and checks the exact pointer, words, target and mark id against the packet. For each of the 65 grade disagreements cp44-resolve.tsv gives my final grade, the exact target(s) or '-' for absence, and the reason for deciding that particular event. cp44-final.tsv applies those decisions to the first pass.

| My initial grade | Second R | Second S | Second I | Second C |
|---|---:|---:|---:|---:|
| R | 416 | 0 | 0 | 10 |
| S | 41 | 16 | 0 | 4 |
| I | 3 | 3 | 0 | 2 |
| C | 2 | 0 | 0 | 3 |

I accepted C8 for C092, C109, C265 because the actual operand is the Break residual of Try::branch. The student’s error or None return is also stated. The other 62 stay as I first read them. Of the 61 S, the second reading flagged 16. Of its 19 S, three are live discriminants with no runtime drop (C119, C174, X002). These stay open. The rest of the disagreement includes wrong or missing variant, field, path, origin or destination. C228 and C115 suggest the newly installed value is dropped or both dropped and retained. C254 uses two tests of n from successive loops as one condition. X086 describes both one success and two successes for the same write.

### Citation audit and future readings

The 726 distinct (row,target) pairs cited in my first pass had a live counterpart in the packet. Of the 802 pairs from the second reader, 39 in 31 rows lacked a target in the packet. Some of the rest cite the MIR event number coincidentally in the range of target IDs. For instance X078 cites the closure header at target 0, while the return move is on 33. Of the 416 R/R pairs, 45 share no target. I kept the direct readings in cp44-final.tsv. Some alternatives are equivalent, such as C064 and C190 where the call has the same text as the dot. C025’s alternate 207 concerns the closure result, while 205 states the capture used as receiver. C096 needs the None leg at 777, not the later copied_right arrow. C067, C375 and X055 point to scope rather than the actual early drop, which is stated on the exit at 16–17, 52–53 and 15 respectively. X028’s 55 covers success, 56 the sampled early exit. X038’s 25 covers the other lane. X042’s 55 and 47 concern node.val and the Box on a false test, while the sampled drop is of node.next at the true break.

Use other readers to locate cases, not to grade future samples on their own. Even an R on ordinary-looking text can be the wrong edge. I will open merged and long hovers in full, check both styles on the immediate path, and retain event and target IDs separately.
