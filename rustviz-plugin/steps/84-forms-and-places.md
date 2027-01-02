# Where the result waits

Take three expressions in the same position.

```rust
let n = x + if ready { a } else { b };
let label = title + if ready { &red } else { &blue };
let list = vec![first(if ready { &red } else { &blue }, &red)];
```

Assume numbers in the first line and Strings in the other two.
The first plus combines two numbers directly. The second moves
title into the first input of Add before choosing a slice for the
second. The list stores a result of first. The choice is an
argument of first. Computing the address of the array store does
not make it a calculation on the two books.

## One table of uses

Keep [the occurrence table](75-roles.md) for the compiler's
syntax. An operator has one more question. Did rustc resolve
a method? The answer decides whether we have an application
or an arithmetic operation. In an application the method's
left operand occupies the receiver position. The right one
occupies an ordinary argument position. This holds for Add
and AddAssign alike. The original left and right roles still
identify their source and evaluation order. No new search for
conversions or arm boundaries is needed.

| Place | A whole non-unit choice | A unit choice | A choice inside some other input expression |
|---|---|---|---|
| Ordinary argument | Save the result | Unit argument | Inside an argument |
| Receiver | Save a value, keep a borrowed receiver out | Receiver | Receiver |
| Indexed object | Indexed object | Indexed object | Indexed object |
| Key or bound | Index | Index | Index |
| Element of a list or value to repeat | Give the expression a destination | Use the unit rule | Begin again at the actual producer |
| Built-in calculation | Calculation | Calculation | Calculation or a more specific inner use |

The application rows describe a **relation**, independent of the
writer and of the proposed explanation. One walk follows the
verified child roles from the operation down. Another starts at a
choice in the compiler's node inventory and reconstructs each input
from parent identities and the actual method signature. Both can
use the same finite relation between a place and a form. Neither
walk can supply the other with a classified input, proposed reason,
source occurrence or stopping point. Test the relation itself as
well as the independent walks. Keep the ordinary priority rule
when several true explanations apply.

## Two ways to find an input

For a free function the compiler's callee span usually denotes
its name. For an overloaded operator the span can cover the whole
application. Use one lookup, at the saved-input check and when
replaying the call. Verify the source of the call, the operator
token at that exact expression, the argument position, the actual
moved place and its single write on this visit. The latter checks
remain those of [83-arguments](83-arguments.md). A method call
does not acquire a choice merely because one of its arguments
contains another call with a choice. Numbering for the words and
the extent of an arm are separate rules.

For the second example title has moved even at an insertion
inside either arm. In `title += ...` the reservation on title
must already be there, then activate after the second argument.
In either spelling the selected loan lasts to the call. A borrow
of the other book that is absent on this visit cannot be demanded
by this occurrence. The usual constraints of other uses, including
an enclosing lifetime, still apply.

## A list element can wait without a loan

In `vec!["hi", "lo", if ready { "a" } else { "b" }]` rustc passes
hi directly. It saves the address of lo and reborrows it before
the switch. No local owns either literal. A reference from a
parameter with no local loan can also wait. A map of loan holders
is therefore insufficient to decide whether the private operand
alive at a switch is accounted for.

At assembly pair **every** moved reference with its actual position
and final use. Relate its reaching definition to that element, using
the literal evidence for constants and the ordinary supplier for
produced inputs, including a preceding save. A switch can intervene
only if a later field contains it. This also excludes using the same
value from a different array or from an earlier occurrence with
identical text. Which loans depend on a position remains a second
question. An empty set of debts can pay for no public arrow.

## Checks to make

The outside reader's 84 cells and five smaller examples all compile.
Before the repair 54 cells draw, 20 have a notice, seven lose the
page and three say RustViz could not check the function. Check the
neighbours of every repaired cell, including a method receiver, a
calculation on numbers, a call in a list and two successive choices.
Move title at an editable position in the second argument. Read
the compiler evidence again after changing which actual operand
or position is offered. Losing a proof must never manufacture an
explanation for leaving the function out.

## A common delivery after a chosen argument

One more check becomes possible once a call inside a list can
receive a choice. In the following example both inputs to pick
and its output have the same lifetime. The body returns x.

```rust
let names = vec![pick(if ready { &red } else { &blue }, &blue)];
```

A single occurrence of pick gives the list one address. On the
first visit its requirements include red and blue. On the other
they include blue twice. Combining **names** takes the intersection
and groups of remainders at that call, exactly as for a result saved
in a binding. Hence “Using it keeps blue borrowed and may also keep
red borrowed.” The two **positions** and the separate loans of blue
remain distinct. The result sign and delivery must link the same
required arguments, even on the visit where they name one book.

The destination changes only the first sentence. Derive the groups
once for every call, regardless of its destination. Independently
check the contribution against the call on one visit, then group
the proven obligations by their actual source occurrence before
reading the common words. Check that a nearby example tying only
the first input has different groups.

## Checking both sides of the token

Two nearby examples matter. A saved first operand of an operator
can finish before the operator token. Check the whole span on
either side. Only the first actual input to a call may precede
the token. Its exact HIR operand, including the entire choice,
was already checked before this ordering check. A list has no
such input before its opening token.

Replace the second literal above with a parameter of type
`&str`. The compiler now reborrows the selected third string
at the common destination. The existing rule for a conversion
after the arm still applies. What supplies the reborrow? A read
or loan has an event on that arm. A literal has its own source
occurrence there and no event. Check the constant against the
selected tail and its type. Require the same adjacent save at
the existing arm boundary in either case.
