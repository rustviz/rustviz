# Who must stay borrowed?

At line 16 of [show](85/which_names.rs), can `w` keep `name`
borrowed without `nick`? Follow the two assignments to `shown`.
The first requires both names. The second requires only `title`.

> By first’s signature, using w keeps either name and nick, or title borrowed.

* **Keep one set of required owners per visit.** The [writer](../src/steps/page/describe/results.rs)
  takes their intersection. After removing those common owners,
  each distinct remaining set is one alternative. The [reader](../src/steps/audit/marks/branch/family/payments.rs)
  instead counts the visits requiring each owner. In
  [label](85/three_titles.rs) all three require `other`. Read
  the rest as “either a, or b and c, or d”. When an alternative
  is empty, the other owners are only possible. See
  [draw and title](85/printed_or_blank.rs).
* **An extra use would depend on the same inputs.** Link the call
  only when every value there comes from that same expression
  and a first conflict is on a required input. Recompute the
  groups [at the break](../src/steps/page/branch/table/gaps.rs).
  On line 18 in `show`, the links include the borrow of `title`
  even though only `name` has a conflict. The [check](../src/steps/audit/marks/branch/family/gaps.rs)
  follows each saved reference back to its call and each call
  back to its loans.
* **Give all reasons for one refusal in one sentence.** In
  [second](85/lost_inputs.rs) line 12 runs on both visits.
  Line 10 runs on only one. Each can be the first conflict.
  The [wording](../src/steps/words/across.rs) keeps the “may”
  with its reason. A missing value or a move can also rule out
  a read. A shared borrow alone cannot, so its own sentence
  stays separate as in [68](68-reasons.md).

The [sentence check](../src/steps/audit/speech.rs) reads the
boundaries between groups as well as the names. Changing those
boundaries [fails](../src/steps/audit/tests/paths.rs) even when
all the links remain. Required lifetimes come from signatures.
They do not say which input the function will return.
