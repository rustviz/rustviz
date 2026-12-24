# Fixing the judge with the page held still

All changes here start from the 4,706 pages drawn by `fddae3f7`. I kept the raw grades, translation and the [first ten proofs](../tools/account_strict.py) unchanged. The three counts in disputes / programs are 6,720 / 2,203 raw, 4,676 / 1,589 matched and 3,855 / 1,252 on the frozen proofs. The changes below are additional tests of those last 3,855 claims. Each needs a witness for the particular disagreement. A successful match is evidence for that part of the claim only. A different objection, even to the same sentence, needs its own proof.

`python3 -IB core.artifacts/judge/rejudge.py DIRECTORY N` applies the first N changes, reruns all their negative controls against the whole set and writes the per-question decisions (same order and length as `instruction-proof.jsonl`). DIRECTORY holds the raw inspection pages, source map, original verdicts and trace. [Inputs](evidence.py) are the challenged assertion, drawn location and endpoints, the actual source and the separate compiler event dump made before the page. None of the rules can read the core's account of where a value went, its loan analysis or the mark's explanation. Controls change the question or take away a necessary piece of evidence. Every one has to stay in review. Summary files include examples and the separate number of programs affected.

## A temporary that is actually dropped

[3,855 / 1,252 → 2,892 / 1,062](review1.json). The disputed fact was either the destination of the operand (506) or an endpoint in the picture (457). An outer call or expression need not be the first owner. An argument can itself need destruction on a normal early return before the call.

[The check](temporary.py) needs a named type, a real unnamed place and a non-cleanup drop of that storage or of an owned part in elaborated MIR. An argument transfer needs the actual move or copy, followed through single-successor direct assignments. A call result needs a returning call to the named function. A borrow going back needs the exact loan, mode, borrower and end edge. The drawn columns and the two ends encoded in arrow IDs must agree. Claims about conditions or about how long a loan lasts stay separate.

All 6,519 controls stayed in review, including substituting another temporary of the same type 290 times, and removing the runtime evidence 963 times. The check finds 17 of the original hundred, all independently graded as judge errors alone.
