# When two uses say the same thing

On `two(&s, &s)` a single statement can underline both arguments. The two loan numbers must survive. On `drop(t); t = next(); drop(t);`, the two values and the intervening assignment need three steps. The visit order gave every repeated action a position but never asked which consecutive uses of the same place could share an explanation. Checking order, or checking that every cause had a sentence, accepted both versions.

[Before the change](main/before.json), [dot_reading.py](../../tools/dot_reading.py) found 241 adjacent equal items on 236 dots in 180 of the main programs. The [extra set](extra/before.json) had eight. This screen compares what the learner reads, including the condition. It counts separated repeats on their own.

[dot_adjacent.py](../../tools/dot_adjacent.py) predicted the changes from those items and the published claims. Require identical subjects, destinations, kind of use, conditions and certainty. For a borrow keep every loan, even when only the number differs. Then compare the whole item, the numbers it points at, all claims and the ordered links to the original causes. The check requires unchanged compiler input and unchanged marks with their reasons.

| Drawing set | Dots examined | Pairs to combine | Dots changed | Pairs left | Wrong links or items |
|---|---:|---:|---:|---:|---:|
| [All affected main programs](main/dot-adjacent.json) | 6,696 | 189 | 186 | 52 | 0 |
| [All affected extra programs](extra/dot-adjacent.json) | 161 | 8 | 8 | 0 | 0 |
| [Five controls](examples/dot-adjacent.json) | 267 | 7 | 7 | 0 | 0 |

The main changes are 83 reads, 30 copies and 76 borrow starts on 140 pages. [40 signs](main/mark-pairs.json) also changed their claim data and kept their labels. The [52 equal pairs left](main/dot-reading.json) include 10 loan endings, 11 moves, five receipts and 26 uses whose typed claims differ even where the words agree. Distinguishing the places in those words remains open. The [step screen](main/dot-steps.json) flags 18 pairings of a member drop with the scope end on two of the selected pages. See [the order check](../order/README.md). The [item check](main/hover-links.json) verified 21,600 sentences, including rejection of missing, doubled and reordered items and changed piece numbers.

The [first trial](order-error.json) failed on the four copies in [assign.rs](../order/controls/assign.rs). The printed text and pieces were exactly right. The first copy on the other arm had lost its position beside the first copy here. Finish matching alternatives for each occurrence before combining consecutive uses. There are [371 passing library tests](test.log) and three ignored. The one test printed in its own subprocess is counted in the suite once.

[Four copies on two arms](split-0.png) · [two loans for one call](split-2.png) · [a replacement between two drops](case-1.png)
