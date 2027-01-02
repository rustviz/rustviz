# A number in a print

Consider these inputs to the same print.

```rust
println!("{} {} {}", 2 + 3, pages + 3, name.len());
```

Only the middle sum reads pages. Only the third expression
borrows name. The print needs three addresses, one for each
number. All are private to this expression. The address of
the first number need not come from the stack at all.

On the pinned compiler a print of `2 + 3` uses a promoted body.
That body adds the two numbers, extracts field zero of an
overflow pair, takes its shared address and returns. The
surrounding function loads the address and reborrows through
it. It can still contain another addition for the assertion
on field one. In a longer calculation it may contain the
first few results and *all* the checks. With overflow checks
disabled, there can be no addition left there.

## A closed calculation

Start at a particular tuple field of the formatter. The
reborrow must have the same type as its source. The single
source must be the previous load of that promotion for that
very expression, with no other use. Check the enclosing body,
promoted index, source interval and result type. Follow the
actual region edges through the reborrow to the field and
the print. Require absence of any new local loan here. This is
different from the ordinary number stored in a local for the
duration of the print.

Read the promoted body from its assignments. It takes no
parameters. A constant scalar has no dependency on a local
in the enclosing function. A built-in operation with just such
inputs has none either. Induct on the assignments to fresh
locals, consuming the actual inputs once. An overflow pair
can give up only its numerical result. Require the entire
block to end by taking a shared address of its sole remaining
value. A standalone address of a literal has one supplier,
the literal itself. Keep that occurrence even for two equal
numbers on one line.

Independently read the ordinary calculation in the source.
Require the same operations, types, operand order, occurrence
and final position in the tuple. The same correspondence
applies when all of this happens on just one leg of a fork.
The checker also inventories the actual addresses in the
expanded syntax and relates each to its own argument. No
reading of the displayed number is needed. The page promises
the uses of the inputs, never the numerical answer.

## Why the extra checks cannot spend a student's use

Keep the compiler's normal edges and its checks. Establish
that the remaining data instructions in the source interval
are closed among themselves. Their writes go to private
numbers, booleans or overflow pairs. Their inputs, including
the operands of assertions, must come from those definitions
or constants. Count the occurrences of every such local in
the entire compiler body. A use elsewhere, a name, a pointer,
a second write or an unaccounted operation defeats this
argument. No call, assignment to a student variable, branch,
drop or dereference can pass for a spare arithmetic check.
These checks can panic. As elsewhere the drawing is for the
normal continuations.

Tests should include two identical arguments, an argument
before a call, checks enabled and disabled, division, unary
operations, a comparison after a sum, an ordinary variable
between promotions, and choices containing the whole print.
Changing the source of a sum, replacing a literal by a copy
of a local or citing the adjacent argument must lose the proof.

## Trial

On nightly-2026-05-01 in edition 2024 I tried 43 such functions
with overflow checks both enabled and disabled. All draw in both
settings. A neighbouring addition on a reference has a distinct
signature. It also needs evidence for that overload. The first
trial of a literal on its own line found a date error. The end
of grouping is the end of the input, while the literal itself
finishes on its own line. As for a sum, reserve those two dates
for their separate uses.

The tests with the altered inputs include a copy of the caller's
parameter substituted for a constant in an overflow guard. The
ordinary calculation in the middle still needs a stack loan.
Erasing either surrounding reborrow loses a region path.
