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

## Can an exception fail?

[Plant false claims](../tools/falsify.py) in copies of the records passed to the accounting step. Keep the original compiler dump. This tests the ten exceptions separately from the independent judge's own blindness test. Change the mode, guard holder, declaration, raw pointer, or subject of the discriminant. For simultaneous reads and writes choose a genuine change where the compiler shows no read on the whole source line, then plant a read on that mark.

* [Before](falsified-before.json) all 3,793 challenges in 1,315 programs went to review.
* [After](falsified-after.json) all 3,739 challenges in 1,313 programs went to review. They include 86 invented reads in 71 programs.
* On each run 747 original read/write cases had no additional eligible write in that file and two pointer cases lacked a separate named non-pointer in the same body. No result is claimed for those. The original 4,542 and 4,488 positive cases still pass.
* In four cases the judge picked a different declaration. All four transfers are present at the source instruction, but stand at the receiving line. For example `ra` is copied at L73 of `ctor_cond_ref_value_1472.rs` and the arrow arrives at L77. The declaration test only proves the choice of local, leaving placement open.

## What got worse in the first round

[Match the two sets](../tools/changes.py) by program, mark, question, cause and reply. For changed replies follow the body, fact key, program point and source row in the earlier table. [Results and examples](changes.json) include programs per cause.

* Of 628 junction complaints, 535 already occurred. There are 70 new fork captions where moving the end down its edge uncovered a dot. A further 23 now test the corrected subject of a loan on the same junction. Six earlier verdicts disappeared or changed.
* Of 748 holder complaints, 579 already occurred. There are 80 new junction captions, 78 questions revealed by correcting the subject, four unchanged states on a line now tested over a different span, three changed choices of loan and four changed lists of holders. The last seven belong to the new grouping of simultaneous restrictions. 119 previous verdicts disappeared or changed.
* Of 89 condition complaints, 13 already occurred and all 76 additions are old destruction decisions now visible through a condition. On `lamp` both copies of one cleanup used the same joined value even though only the early return still owned it.
