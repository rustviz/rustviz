# Why the checks missed these

I compiled the six examples against 66565262 and ran the supplied strict check and blind mutations on those exact pages. There are 337 decisions. 320 were confirmed, seven contradicted, ten undecided. All 162 mutations with a proof were rejected. The programs are outside the regular 4,706. These are their own numbers.

1. All four `grid` pieces L3–4 through L6–7 pass the line "Until L3". The restriction at the gap is correct. The strict check tests for an end that is too late. `truth/strict.py`, `over`, skips even that probe if the preceding line is earlier than the end of the piece. The blind check, `until`, moves the line number one line if it can prove the change false. It could do that on none of the four lines. The normal line check inserts a use at the gap, where there is indeed a restriction.
2. Eight clauses with `val` and two about its moved value are all undecided, on the grounds that the name is absent. The header as a source name gets no question of its own. These results do not enter the contradictions. There are no undecided answers on the other five pages.
3. All six “moves into branch” and four `deref_mut` claims pass. The operations and immediate callees do exist in MIR. For `from_residual`, four checks confirm “the caller gets an Option”, true on the early exit. They ask nothing about the name of its source. The structural test accounts for the MIR instruction and endpoints. It has no requirement that the reader called the function named in a hover.

The seven contradictions include both L3 arrows and dots for missing `a` in `c_two_conditions`. The others are two about `cell`, and one objection that the first loan on the `s` line in `f_two_loans` stops before L6. The restriction on `s` lasts through the second loan.

I will keep these verdicts and counts and add separate checks for correspondence with written names and calls, for a forward limit on each piece and for all exits. No change to the supplied scripts.
