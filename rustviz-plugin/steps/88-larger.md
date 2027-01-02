# Which mutable reference reaches the caller?

In [bigger](88/higher_score.rs) both integers are read. On the
first way only `a` supplies the address. On the second only `b`
does. The arrow on line 4 starts at the supplying occurrence.
Try the two lines of [select](88/select_score.rs) separately.

* **The test leaves each input in place.** The
  [source rule](../src/steps/written.rs) takes a tail of blocks
  and choices without statements. Tests use literals, copies,
  reads through pointers and calculations on Copy values. Each
  leaf reborrows through a mutable parameter of the result type.
  The borrow can be written out as in `smaller`. A move of the
  pointer itself is outside this rule.
* **The selected borrow reaches the result by one chain.** As
  in [87](87-returning.md), keep the supplier through each
  adjustment. Include the final [adjustment of the function
  body](../src/steps/replay/outline.rs) before its own scope
  closes. From the return place the [reader](../src/steps/replay/loans.rs)
  follows each temporary to the instruction that reborrowed
  the preceding one. The two region edges must meet at that
  instruction's loan. [Resolve the leaf](../src/steps/audit/listing/fields.rs)
  to the very parameter at the other end. Its reborrow stays
  live at return.
* **The signature alone cannot pick a parameter.** Both
  [readings](../src/steps/written/interface.rs) of the
  [signature](../src/steps/lowered/interface.rs) require all
  reference inputs to be mutable with the same late-bound
  lifetime as the result. Check the [region](../src/steps/replay/loans/relations.rs)
  against all the loans reaching the return place. For each
  intermediate local keep just the loans that reach it and are
  issued on this visit. They must be a prefix of this visit's
  chain. In `first` the second parameter shares that lifetime
  but supplies no loan on any visit.

Keep the bounds of [54](54-mutable.md). No lifetime bounds,
extra parameter that needs a drop, explicit return or statement
before the tail. This step describes the definition. A call
with several possible mutable suppliers still gets a notice.
