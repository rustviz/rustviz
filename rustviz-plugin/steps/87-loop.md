# A loop without an exit

[86](86-while.md) split a while at its header. Its two successors
left another single-visit assumption in plain sight. Every cycle
still had an edge to a normal return. In particular an unfinished
loan always had a possible later end outside the cycle, each active
outer binding had a final close somewhere, and a step with an empty
list of choices was the prelude.

Take these three assertions away together. A piece starts either at
function entry or at the head of a loop. It owes its own finite tree
of choices and one destination per leaf. There need be no leaf at
Return. A plain `loop` with no targeting jump has exactly one way in
from outside and a body which comes round again. The body can have
arbitrary ordinary choices. There is no dispatch at the head. Its
ordinary edge precedes the body's first editable break. The later
loss of an outer slot has to be witnessed on an actual continuation.
An infinite path where it remains in storage owes no final close.
A block local still closes on every visit leaving the block.

For a proposed use, demand still starts only at a use. An empty
cycle creates none. A read of a surviving reference can require a
loan at every point of a cycle including the header, without any
last use at which the page should draw an end. Finite prefixes
suffice. Up to each new cut the induction of 86 is unchanged. Every
finite prefix is covered by the reachable entries and transfers.
If a payment, conflict or use is missing, its first omission occurs
on such a prefix. The assertion that a path will eventually reach
some operation plays no part in this argument.

The checker needs to establish independently that this head cannot
leave. Read the typed role of the loop and the adjustment on the
loop or enclosing block. Account for the compiler's private storage
of type `!` including its origin and mutability. The name has no
value. A marker cannot supply a return, read, write, borrow or drop.
Follow the real successor of the FalseUnwind and require each real
body path to return to this head. Track the analysis successor
separately. Count the input leaves plus the leaves through the
body. A fictitious empty skip would add a leaf, permit an invented
final question and mask a missing mark.

The drawing needs a single return from the body brace to the
keyword. There is no right-hand arrow and no decision to pin at
the keyword. The lower end of the left arrow has support from every
body visit, the upper end from precisely the destinations of those
edges. This remains true if both trees have empty choice keys or
the page has no named column. An incoming move before the loop
cannot be called a move in an earlier iteration.

## Predictions before reading the compiler

Use the pinned Linux nightly and Rust 2024. Expect Rust to accept a
plain loop, with or without a trailing semicolon, a loop which takes
and repairs the same String, a local taken on only one arm, a
reference read on each visit, and a reference reassigned after its
read. A sole unrepaired move in the body should get E0382. A write
after reading a reference which is reused in the next iteration
should get E0506. Expect an extra move of an unused String above an
empty loop to work, inside it to fail, and no place below the loop
to ask. Expect no reachable Return or drop of a surviving argument
in the analysis body. The body-local String should still have a
drop even when one arm moves it out.

In a tail position expect NeverToAny on the loop and a private
mutable temporary. With a semicolon expect the adjustment on the
outer block instead, plus an immutable discard with a live marker.
For a function explicitly returning `!` expect no adjustment for
the tail. In an ordinary function returning String the destination
of the adjustment can be a String, but no String can be delivered
on a real exit. Compare all of these with the actual compiler
before using the storage argument.

## What the pin actually needs

The HIR adjustment on the enclosing block can be NeverToAny
even when both types are `!`. Looking for it in THIR is not a
complete test. On this pin the conversion to THIR in
`rustc_mir_build/src/thir/cx/expr.rs` drops the identity case.
The declaration, the loop and the block each have a role.
[The control reader](../src/steps/loops/compiler/forever.rs)
checks their types and adjustments separately. The signature's
own `!` belongs to the declaration. The callable signature
reader still has no rule giving a result to a call of that type.

With a tail and an inhabited return type the compiler has a
private mutable destination at the loop. With a discard it
can have a destination for the enclosing block and a separate
immutable discard. Only the latter opens. For a never result
there is no separate mutable destination. Count the occurrences
of every local of type `!` including the return place. Only the
verified opening marker, if any, may contribute a count of one.
The other counts must be zero. A marker is no evidence of
ownership.

## A real first choice

The first choice on an arrival can be an ordinary `if`, or there
can be none. This affects several different readings of a page.

* The arrival, before any decision, takes its occupants from
  the cut. If the head has no test the body starts at this
  same cut. [The position table](../src/steps/page/branch/table/visits.rs)
  then checks participation of the whole body outside its arms
  against all the arrivals.
* The reader checks a fork on its own source site. Only a test
  with the site's actual role gives rise to the two loop
  successors. In particular, a loan ending outside any proper arm
  in a plain loop ends at a position crossed by every arrival.
  The end itself can still be owed on fewer arrivals.
* The direction of a return edge comes from its endpoints. An
  earlier move comes from the earlier event on each witness.
  The first choice on either side of the edge can establish
  neither fact. On an arrival without a dispatch, a required
  later operand must be in the next body. Publication still
  has to find that operand from the compiler records.

## Two receipts even without a choice

In [replace_a_book](87/every_iteration.rs) the compiler accepts
the replacement on L69. The draft drawing stopped as it tried
to read the old destruction. It had combined the old destruction
and the new delivery into one sentence, as for the straight
replacement on L8 of [a_new_book](87/a_new_book.rs). It then
tried to qualify the first half independently. A visit without
a decision need not be the only visit to the operation.

Plan now asks whether the paths consist of a single complete
straight walk before choosing that combined representation.
The reader has a different test. A straight walk starts at the
function entry, has no choice and ends at the function exit.
A prelude has a successor, even when it has no choice. A body
starts at a different entry. Thus both retain their own old
receipt and their own new receipt at the same position. In
`replace_then_give_away` on L23 only the arrivals with the
original book owe a destruction, while every arrival must
deliver a new book. The same test keeps the reader's ranks for
the closes at L33, second before first.

## What was tried

[The edit test](iterations/plain.rs) substitutes a statement
at each question and compiles the resulting functions on the
pin. The five groups contain 44 plain loops and one while,
plus their helpers and straight comparisons. Rust refused 782
of 1,389 edits. The test also counts the actual drops on
one and two visits and checks E0382 and E0506 on
[cannot_repeat](87/cannot_repeat.rs). The [page tests](../src/steps/loops/tests/plain.rs)
read the marks back, changing a use, an age, a choice, a drop,
an edge or its incidence, one at a time. A separate
[compiler test](../src/steps/loops/compiler/tests.rs)
changes the location, mutability and number of storage markers.
These tests sample the premises about the pinned compiler and
the layout. They give no claim of completeness for a different
compiler or for arbitrary compositions.

This step admits a single direct final plain loop, a tail or
discard with no jumping statements. A statement after it would
require an account of unreachable code. A targeting break
would require a new ordinary successor, a different result
type and storage proof, and individual closes charged to the
jump. These are separate obligations.
