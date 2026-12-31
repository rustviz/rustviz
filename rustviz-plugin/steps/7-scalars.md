# What changes when the value is a different primitive?

**Each supported primitive has the type rustc resolved and follows the copy rule, even when the source gives no type at the point where the value arrives.**

In [inference](7/inference.rs), `start` gets the type `u8` from the next
statement. The same numeral passed to `wide` has type `u64`. A byte
literal and a character literal can show the same letter. Their
recipients hold a `u8` and a `char` respectively. In
[numbers](7/numbers.rs), follow the signed minimum back from the
caller arrow to the minus sign. The two floating types have distinct
names too.

## Why the existing argument applies

The [written reader](../src/steps/written.rs) matches the compiler's
resolved type constructors at the signature, binding and expression.
The [instruction reader](../src/steps/lowered.rs) compares the actual
MIR types to rustc's interned primitive types. This includes pointer
widths and exactly the two floating types `f32` and `f64`. The agreement
check still requires equal kinds for each slot and the result. A type
alias has the same identity as its underlying type. A new struct does
not acquire that identity from its name or representation.

Each additional kind is Copy and has no destructor. Induct on the
[existing transfers](2-values.md). A read preserves its receipt, a
write replaces one scalar without a drop and a call uses precisely
its argument occurrences. No step can turn a scalar into an owner.
Only the type of the transferred value changes the [words](../src/steps/words.rs).
The [page tests](page.rs) check the delivered caller, assignment
and return sentences. The [library controls](../../rustviz-lib/tests/delivery.rs)
ask rustc separately about each offered use when `RV3_ORACLE=1`.

This claim concerns which value is read and which type arrives. It
makes no prediction about the numerical result of a call. A character
can go to an ordinary function, but the special String constructor
still accepts only a string literal. The [signature tests](check.rs)
also keep arrays outside.

Run `cargo test --locked -p rustviz-plugin --test steps` and
`cargo test --locked -p rustviz-words`.
