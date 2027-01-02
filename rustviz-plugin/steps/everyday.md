# What goes into a method?

## Read the first argument before the others

In [refill](everyday/taking.rs), put `item`, `saved` and
`other` side by side. The call on line 2 has two inputs.
Filling in the second one changes the first column.

| Line | Transfer | State of item immediately afterwards |
|---|---|---|
| 1 | A whole option arrives from the caller | Full |
| 2 | A thick arrow from item to `unwrap_or` | Empty, open for assignment |
| 3 | `String::from` supplies the new `Some`, which fills item | Full again |
| 4 | The backup String also goes into `unwrap_or` | Full |
| 5 | The result String goes to saved | Full |
| 6 | A thick arrow from item to `unwrap`. Its result goes to other | Empty |
| 7 | A thin dashed arrow lends other for printing | Empty |
| 8 | saved leaves for the caller | Empty |
| 9 | Only other gets a triangle | |

Nothing can make the first input refer to the option on line 3.
Also, the backup goes into the call whichever variant the first
input has. In `copy_first` the transfer on line 12 is thin.
Just before line 13 a student can still read item. Try the same
insertion before line 3.

## A · Which receiver?

Keep the resolved [method interface](methods.md), the restrictions
on reference inputs, the closed result and every other membership
test. Extend the first input with one alternative. The written
receiver must be an ordinary admitted argument with **no
adjustments**. Its type, the selected `Self` and formal zero must
all be the same closed value type. It can be a variable, a call
result, a whole construction or even an explicit copy through a
reference. The borrowed alternative keeps the exact autoref and
pointee checks.

A matching formal type alone would lose information. In
[deliver](everyday/by_value.rs) `Self` is Letter. In `borrowed`
rustc takes the address of the String to supply `Self = &String`.
In `already` a pointer can be supplied directly. Both pointer
cases stay outside. In `boxed` even a closed first input
`Box<Letter>` differs from `Self = Letter`. In `implicit` a
built-in dereference intervenes. Compare `star` in the first
file, where the student writes the dereference.

## B and C · Who may still use the variable?

Substitute the receiver expression for argument zero of an
ordinary call with this signature. Evaluate it once, before the
remaining operands. The [whole value rule](13-wholes.md) says
whether the transfer from a named place moves or copies. A
computed receiver instead consumes its own result once. The saved
value contains no local reference. This adds no path to any
later reference demand and no reservation. A copy can still
obstruct an earlier exclusive loan, and a move can obstruct both
kinds. A later argument sees the updated state of every slot.

Thus the insertion and holding arguments for [calls](11-calls.md)
and [mutable inputs](16-exclusive.md) apply without change. At
a break in the fallback block of `refill` the old owner is gone
even though the call has yet to receive its last argument. The
event that reinstalls item has a new receipt. Only this receipt
can supply line 6. Nothing here predicts whether a method returns,
which variant it saw or which of its inputs it destroys inside.

## D · Two readings

The [source walk](../src/steps/written/borrowing.rs) checks the
resolved item, its substitution and the adjustment list.
The [instruction walk](../src/steps/lowered/borrowing.rs) starts
with the actual `FnDef`, obtains `Self` from its parent and
compares the instantiated signature with the actual operands
and destination. A borrowed first input still needs a fresh
receiver of the right mode. On the value branch it uses the
ordinary operand proof. In particular, follow the producer of a
scratch operand. A final `Move` from that storage can deliver a
copy of a named variable. Pair every method token and resolved
item with the instruction the [outline](../src/steps/replay/outline.rs)
requires. A written star can require a load even on a receiver.

The two [Book](../tests/book/README.md) options illustrate the
distinction. In [unwrap_or](../tests/book/c6_09_option_unwrap_or.rs)
rustc copies x into a temporary, then moves that temporary to
argument zero. The later `is_some` can borrow x. In
[expect](../tests/book/c9_03_expect_string.rs) rustc moves
maybe into a temporary, then moves that temporary too. The
message has its own shared input. The returning String belongs
to s. In [into_name](../tests/book/c5_07_method_self_consume.rs)
we see the move of the entire Person. The field belongs to the
implementation, which has a separate notice.

## E and F · What can be read back?

The [page check](19-answers.md) receives the ordinary ordered
call with argument zero present once. Recover each consumer by
its operand identity. Check the first source, mode, destination
and its links like every other argument. A by-value input needs
the transfer of the right width even when the method takes other
borrowed inputs. Reading the dots backwards in `refill` reaches
two different receipts of item. No new mark, hover or premise
about a receiver is needed.

A second use of the same argument rule occurs in
[printing call results](printing-calls.md). In `waiting`,
`pop` returns a whole value, `unwrap_or` takes it by value
and the formatter receives an address of the resulting number.
