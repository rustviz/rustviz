# Repository run after the combined branch

[The side by side counts](a.json) compare the combined run in j10349 with the page producer through 23354ae62, including the Unicode fix. The new run asks for strict issue results and adds [render_budget](render_budget.log). It ran the 19 integration suites with the local plugin, separately from the library tests. 504 passed, ten failed, two ignored. The combined run had 501 passed, ten failed, two ignored. A failed suite sometimes represents many failed checks.

* The last element of a slice in two learner cases now has an arrow. A macro notice check in no_crash now passes. The Book still has one dispute, fixture_facts 14, learner 32 and regressions ten. Two more concern user macros and a skipped variable.
* The pages check rose from one new finding to 3,899, including overlong headers after the new target rules.
* The drawing checks still disagree with their old lists. The first reports 46,668 findings and 46,636 differences, previously 47,082 and 46,831. The second reports 22,561 findings and 22,521 differences, previously 22,562 and 22,521. [Per-program changes in NEW reports](changed.json) include 19 increases and 216 decreases on drawing and four each way on drawing_routes. Net increases by rule are one backtracking arrow, nine pointer misses, three reports of a gone value looking alive and one broken way. These are reports to investigate. The counts alone establish neither a fault nor a repair.
* [repo_comparison.py](../../tools/repo_comparison.py) reads one Cargo log per suite in the old and new directories. The old issue reader found 275 of 276 on the combined run. Here it found [273](replay-a.log). The additional failures were the assignment inside an argument to a FnOnce in 1704 and two successive copies on the same row in 1705.

## Reading a transfer again

Since a single borrow could reach several holders, the checker has written a list of routes. The issue reader asked an array for a field named `to`. It silently used the immediate operation when it found none, so the two ends of a hidden temporary no longer matched. The existing test for the inventory format had no routes.

[All 5,625 entries](routesb.json) were lists. Each of the 3,243 moves and 421 copies had one route. Among the 2,328 with a named recipient or call, 562 went through another input. In 1704 the move from g enters f at point 53 after starting at point 51. In 1705 n goes into x at points 8 and 12 after being copied at 7 and 11. [issue_routes.py](../../tools/issue_routes.py) reads dumps saved by RV3_FACTS_SAVE.

The reader now demands exactly one endpoint for a move or copy, and still understands the original single record. [The same 276 dumps](replay-b.log) and [a fresh strict run](rv3_issues.log) each pass 275. [issue_priors.py](../../tools/issue_priors.py) changes the three transfers singly. With the [nine edits](plants.log), a wrong recipient fails the original ordering assertion, and a missing or double route fails the format check. All original expectations are unchanged.

1779 is still red. The reader gets an element passed to `vec!` where the expectation wants the finished vector and lacks the unwind edge for an earlier call inside the macro. These are separate questions from reading the transfer.
