# A move back into the same place

On line 52 of `reassign_branch_value_1010`, `y = if c { y } else { m }`,
the dot knew that either name could supply the value. The arrow for the first
operand said it always did. The drawing gave every arrow an empty set of
contributors. It needed to ask which dot the arrow **starts** at, after
choosing its written occurrence. That dot already knows all its contributors.

The previous delivery check required a receipt to agree with the store and
did count differences with arrows. It never required the two descriptions of
the departure to agree. Its planted changes touched the store and receipt.
Using the arrival for all arrows would be wrong too. A call in one arm gives
its result there, though the variable at the join can have another supplier.
That experiment broke both existing tests for a shared return and a call
supplying a shared store. Both still apply unchanged.

## Counts and evidence

* Out of 582,151 main marks only `y>y@L52:arrow:move` changed. It now
  says “y may move into y.” Both marks point at the single `y` at columns
  15–16, zero based, on the same fork. See `actual-0.png` and `actual-1.png`.
  All 9,602 extra marks stayed the same. On the four examples 22 arrows
  changed. The independent reader went from 143 to 142 main findings and
  stayed at 12 extra. All 408 active library tests passed. Three were ignored.
* `transfer_proofs.py` matches the giving operand, body, point, jump and
  way across the two marks. It checks direction and transfer data, certainty,
  timing, source bytes, fork and actual compiler targets, a corresponding
  claim (including aliases) and a visible hover item linked to the claim.
  Before, one main and 22 example pairs failed. After, all 10,911 main, 297
  extra and 93 example pairs passed. Replacing any one of seven fields on
  each passing arrow failed the comparison in all 79,107 trials.
* The check does not require identical bullet lists. On main there are
  2,091 different hover records. Two different claim lists are joined
  components with separate operands in
  `inline__tooltip_component_certainty_array_alternative_and_join`.
  On the examples `seen-0.png` and `seen-1.png` highlight separate
  occurrences of `a` on one row. `seen-2.png` shows a copy, `seen-4.png`
  a field. **A separate visible problem** in `seen-3.png` is that
  `own.rs` line 7 has its loop at line 10. Its operand is right. Its
  position needs a check of the rendered ends.
* The 200 inserted uses in `delivery-probes.json` checked consumption in
  either arm and after the assignment, across row breaks. rustc accepted
  140 and gave E0382 on the inserted use in 60, all as expected.

## Scope

`arrow_sources.py --baseline` counts all transfer roles, including
unmatched results and several descriptions of a return. Run `check_scopes.py`
on those full page directories to group the disagreements. Here the exports
keep totals and one pair per kind, plus `128contexts.log`. Of the 7,156
main return arrows, 399 differed in certainty from one end. Each agreed in
transfer, timing, certainty, fork and source bytes with the other end. Of
16,984 result arrows, 5,857 have no matching dot in this comparison and
237 differed in certainty. All 237 are individual calls and the shared dot has
a fork. See `actual-2.png` and `actual-3.png` for `fallback(ra)`. These are
observations, not a proof of every return or loan. In particular the 16 loan
claim differences and 15 loan transfer differences remain in the counts.

Run the two scripts in `../../tools` on the directories from `pages.py
--checks`. Give `transfer_proofs.py` the option `--baseline` to collect
all earlier failures. `delivery_probes.py` takes the output directory.
`views` records the browser hovers and visible positions, in picture order.
