# What is counted

The raw columns are utterances from the independent judge. A single mark can make several claims. A claim about a holder and a claim about its limit are separate. A contradiction stays in the raw result even when a compiler dump proves the asserted action. The measurement counts require the exact place or endpoints in the claim. They concern the particular disagreement only. For example a discriminant read and a payload move can both be proved and still lack the condition of the move.

| Run | Raw | Matched | Matched with additional instruction evidence |
| --- | ---: | ---: | ---: |
| Before the first repair | [12,861](programs5.json) | [10,690](baseline.json) | [8,319](before-instructions.json) |
| After the first repair | [10,398](programs7.json) | [8,257](first-repair.json) | [5,910](after-instructions.json) |

The third column keeps the original comparison. The fourth also checks the following in [account_strict.py](../tools/account_strict.py) with `--check-instructions`.

* A read of the discriminant and a move of the payload both appear on the actual mark. Require the discriminant assignment's input and the move operand in the compiler dump, at the exact locations, in the same body and on that same source line.
* A binding can have a separate local while its guard is evaluated. A direct reference assignment to that compiler local proves who received the borrow. For a claim about the last holder, also require that the local is a live holder immediately before the release.
* Rustc can omit a shared reborrow from its set of tracked loans. The reference assignment itself must appear at the exact MIR location of the mark, with the complete subject place, mode and matching source line.
* For an end at the start of an arm, the judge sometimes names the predecessor as the end. The exact release edge must occur in a separate compiler dump with that predecessor, the named place, mode and loan. Its successor must be on the mark's source row and the loan must already be gone there.

[The recorder](../tools/ask_limit.py) saves each original verdict per program. [The observer](../tools/trace_verdicts.py) replays the questions, checks the sequence and identities, uses the recorded grade and reports changes on replay. The earlier run without individual records is verified against its TSV by mark, form, kind, way and cause.
