# A number in braces

    println!("{} {}", x,     { x = 0; 3 });
    println!("{} {}", { x }, { x = 0; 3 });

Take x to be a mutable i32. In the first call rustc reports
E0506. In the second the same assignment is legal. A pair of
parentheses around x would leave the error in place.

## The generated address has an operand

Apply [84](84-format-arguments.md) to the actual operand under
the generated address. Taking an address of a place protects
that place. Braces deliver a value. In the second line the
value has already been taken out of x by the time the second
argument starts. The address in the tuple points to the
private copy. Apply the same distinction to row[0] and
{ row[0] }. The second permits clearing a Vec of numbers in
the next argument. A borrow of its element would forbid that.

A choice of two Strings also produces a value. An argument
that names a String lets the printer borrow the original.
An argument in braces moves it into the private destination.
In either arm of an if that ends in a String, move that arm's
String into the **same** private destination there. Drops of
other locals can intervene. The generated address borrows this
destination after the join. It cannot stand for a loan of the
supplying variable. Apply [20](20-printed-values.md) to the
storage and its destruction. Use A in printing-a-choice.html.

Conversely a value can itself be an address. In

    println!("{} {}", if ready { &red } else { &blue }, {
        red.clear();
        3
    });

the inner loan is still required by the first argument.
The compiler rejects the clear with E0502. Replacing red
with blue gives the same answer. A clear after the print
is legal. A choice of red and blue by value instead gives
E0382 on either clear, including after printing.

## One definition on a visit

Use [116](116-waiting.md). Enter each supplied value in the
ordinary position, including a choice as an argument.
There are two uses of a selected String. The generated
address uses the saved value. The tuple takes the address.
Do not charge the original String again. For a number or an
address the private storage is silent, as in a plain call.
Check the private use all the same. A calculation can
already have several writers in the instructions, as in
[80](80-short.md). One producer per *visit* covers both
this fact and any number of arms.

In the instructions follow the operand of the generated
reference back to its place. Require one definition on every
arrival, no intervening change to its value and the use
of that exact place at that operand. Follow the selected
leaf through the normal arm, block and adjustment rules.
The enclosing extent identifies the particular argument.
A statement or another arm in that extent cannot stand for
its supplier. Intervening departures must still be paid
in order. A promoted calculation has its own body. Its
statement in the enclosing function loads the address
and makes no loan of an author variable.

## What to read independently

The typed expression behind each generated field gives
the page check the position, whether the author gave
a place or a value, the actual statements and possible
suppliers. Check the selected leaf on every visit. At
that point require the move, copy, loan, calculation or
call, followed by any intervening departures. At the
field require the actual private place and the operand
in the actual tuple. Require the complete package down
to the consumer and the reverse order of destructions.
Use the actual declarations and lifetime positions to
find every address required at the sink.

For an earlier argument and a block in a later one, test
answers about a statement in the block. For two arms on
one row, require the paying arrow or mark to link to its
own value on precisely the right visits. The shared
loan of a chosen owner belongs to the whole input. Its
one drop belongs to the invocation. Neither can migrate
onto an arm. A saved operand needs no second transfer
of ownership. The copy into the private number and a
move into private ownership must both be readable where
the value was taken.

## A quiet change of holder

The break before the first let in `the_name` of
[printing_a_reference](84/printing_a_reference.rs) is
already **after** the generated address for the first
field. That address has taken over from the temporary
containing the selected reference. No extra loan of a
named place begins there. There need be no public event
for this change of holder. Bound the possible compiler
locations of an insertion in a field by the preceding
generated addresses and this field's address. Take
their order from the actual operands of the tuple.
In `an_earlier_name` the first placeholder names a
capture, evaluated last. Reversing the bound there
would forbid a clear which rustc accepts.

At the other end, a release and a destruction can have
the very same source position. In the independent walk
keep the set of borrowed temporaries not yet retired.
At completion of a call every address of such a value
among its arguments must still have its value in the
set. This applies also to an address in the generated
tuple. A change to both histories that moved the drop
of the book between its loan and the print's completion
showed why a check of the byte alone was insufficient.

## The last calculation of a block

Promotion can take just the last expression. Rust may
store one constant for `{ n += 1; 2 }`, but the
assignment is owed on every evaluation. Match the
promoted code to the last expression. Visit every
statement, departure and drop as usual. Place the
use of the resulting constant at the enclosing field.
Look up a directly printed macro through its invocation
before asking for the enclosing field's spelling.
The generated address of `vec![a, b]` can have a
span in the definition of the macro.

## Reading it back

A single ring on an unnamed column has two uses. Before
the address it joins the ways supplying the value. The
first dot for each visit must be inside the corresponding
arm and its support must lie within that arm. After the
address a ring can introduce two endings of an if let
subject. Verify a separate end on each leg in that case.
Without such a split, one end after the loan must match
both its extent and its visits.

The tests in [printed](../src/steps/audit/tests/answers/printed.rs)
alter both histories. The installed page test reads the
four printing lessons using the public listing and figures.
In 71 functions it read 2,247 hovers and checked 879 compiler
edits. A separate table of 550 programs gave 490 drawings,
40 compiler rejections, 10 notices for density and 10 for
a direct dereference. `{ *p }` in the same positions
draws. It produces a copy. The direct spelling needs the
loan of the place reached through p.
