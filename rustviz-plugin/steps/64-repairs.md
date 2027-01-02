# Which operation matters here?

## What puts the brackets on this arm?

In [arm_prefix](64/arm_prefix.rs), a word is printed only on the
first arm. It is safe to change `line` after the print. No borrow
for that slice is issued if `show` is false. In
[arm_argument](64/arm_argument.rs) each of the three arms passes
a different slice to the same function.

**The subscript witnesses its own arm.** The [arm check](../src/steps/replay/control.rs)
needs an instruction in the body of the chosen arm. Rust has marked
the assignment that makes the range as generated. It cannot
supply a written position by itself.

* The [instruction reader](../src/steps/lowered.rs) admits such a
  generated assignment only for a range aggregate. The [type
  check](../src/steps/lowered/indexing.rs) identifies the operation
  consuming a range as the shared index operation.
* The [replay](../src/steps/replay/mod.rs) saves that exact local
  until its move as the second operand. A second key or an
  unconsumed key at the end of the block stops the replay.
* The arm starts and ends at block boundaries. Its visit must
  therefore include the call with its written brackets. The
  aggregate still participates in the order check around a drop.
  It supplies no independent witness. Other generated instructions
  need their own rules.

The [tests](indexing.rs) check the three positions and three sets
of visits. They also ask the compiler about a write before and after
the print. The same [limits on subscripts](64-ranges.md) apply.

## What prevents a later use of f?

In [print_pointer](64/print_pointer.rs), the call to `view`
borrows `a`. Its result goes to `e`. Next, `f` borrows what
`e` points to. Look at the print on line 11. It borrows `e`
itself. Try using `f` to change the string again after that print.
The new use would extend the second borrow across the print.

**The blocking operation identifies the place.** For every loan
needed by this reference, find the first later operation that
would conflict with extending the loan. The first of these
operations gives the reason on this path. The [drawing](../src/steps/page/describe/loss.rs)
uses the binding of the affected loan. The [independent check](../src/steps/audit/contract/loans/conflicts.rs)
requires the conflicting operation to name that same binding.
The operation tells us whether it used the pointer or what it
points to. Its own token supplies the last link in the reason.

**The signature explains the loss only for a required input.**
The [writer](../src/steps/page/describe.rs) looks up the affected
loan among the required inputs of the call. In this example the
print conflicts with the loan through `e`. The call required the
loan of `a`. Those are different loans. The [sentence check](../src/steps/audit/contract/statements/suppliers.rs)
traces the assignments back to the call and checks the membership
of the affected loan. Even two borrows of the same variable can
have different roles.

**Two paths can give different reasons.** In
[which_borrow](64/which_borrow.rs), the other arm borrows `a`
mutably. Only that arm needs the signature to explain the loss of
`f`. At the join, collect the reasons by place. Include the
signature once if any reason needs it. The [check of the conclusion](../src/steps/audit/contract/conclusion.rs)
requires every place, cause and date from the incoming paths.
The place is certain only if every path names it. Both reasons share
one conclusion. A link to a supplying call comes first. Each
reason then cites the declaration, the original borrow and the
conflicting use in the order the reasons appear. Two reasons can
cite the same borrow by the same link number.

[The compiler tests](page/pointer_losses.rs) try another write
through `f` before and after each operation and after the arms meet.
The [checks of altered accounts](../src/steps/audit/tests/answers/returned.rs)
substitute the loan of `a` in both histories. They also change
the name and the use of the star in the sentence. Each change
prevents publication. This argument uses a single installation
of the result and its [reborrow chain](54-mutable.md). Assigning
different references to the same name on different arms needs
the more general rule.
