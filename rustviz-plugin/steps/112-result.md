# 112 · Both arguments of Result

In [choose](112/outcomes.rs) the two variants take different
types. In [distinction](112/outcomes.rs) a struct called
`Result` occurs in the first argument of the standard enum.
The heading says `Result<crate::Result, Failure>`.

## Rule

Extend [13](13-wholes.md) with the standard `Result<T, E>` on
the same terms as a local two-variant enum whose fields have
exactly those instantiated types. Allow construction under the
conditions of [14](14-construction.md). Keep the old selection
rules for now. In particular, checking a constructor expression
uses the variant definition and every operand's type. It adds
no permission to pass a reference inside an owned value.

## A to C · What the type adds

At a node `Result<T, E>` make two products, each with one
child. Forming a finite value of either child suffices to
form a finite value at the node. The least fixed point gives
exactly finite construction trees by induction on the round,
counting each constructor as one level. Require every reachable
type to meet the closed language and finite value tests. Thus a
cycle through one alternative can have a finite witness through
the other. A reference hidden on either side still rules out
the type, even if the body exclusively constructs the other.

Use the Copy and drop answers for the **instantiation**. Now
the construction, replacement and exit cases have exactly
the hypotheses of the previous enum proof. No new editable
place exists and no operand inside the object can carry a loan.
Hence neither the edit equations nor their lifetime premises
change.

## D to F · Identity and printing

Identify the library item in both readings by the compiler's
diagnostic item and check its arity. The first reader visits
the two products. The second substitutes the two clauses for
the actual arguments of the item in MIR. In either order the
same least solution is reached. The checked aggregate has a
single operand of the instantiated field type of the selected
variant. This gives the exact earlier correspondence for the
read, consumption, assembly and delivery.

Print the two arguments in order, retaining the ordered list of
local definitions reached in them. Reserve `Result` in headings,
qualifying a colliding local type as for `Option`. The repeated
description on a break can abbreviate the arguments together
under the existing length and linking rule. The whole heading
is still required. No new kind of mark is needed.
