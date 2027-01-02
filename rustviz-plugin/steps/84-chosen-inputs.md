# Which score went into the list?

In [first_score](84/written_in_macros.rs) the mark at 1 and
the mark at 2 both say “This value goes into ◇1, a new
Vec<i32> (element 0).” Follow either way. The first element
is supplied once. The list is complete after the choice.
This is sketch A.

## One rule for taking a chosen input

Apply [83](83-arguments.md) to each whole input. Use the
written position on one side, the private place taken by one
instruction on the other. There are two useful distinctions.

* A list has a head and ordered positions. In the comma form
  the positions are the operands of the checked array store.
  In the repetition form they are the value and length of the
  checked repetition call. This identification comes from
  the existing checks on the library expansion. A match on
  the name of the macro would be insufficient.
* A choice has an extent and a selected written value. Give
  the same position to the whole choice on all visits. Follow
  the selected block tails on each visit to find the supplier.
  In particular two identical literals have separate tokens.
  A short circuit in a tail keeps its own right and skip ways.

The written account saves each chosen input once and uses that
save in exactly its numbered position. For the compiler account
start at the moved operand of that position. Its argument span
(or the extent of the private local for the array operand) must
be the choice. Require one fill on the visit, the selected value
at that fill and a take after the choice at that exact instruction,
head and position. This also checks a value waiting across a later
choice. Apply the existing rules for the last reborrow and for
addresses held by constructions. A save adds no loan and does
not end one. For a list of addresses the later use of the list
can keep the addresses needed.

## Read it back

Keep the save as evidence of delivery. Show its supplier.
A name, borrow, call or construction already supplies an arrow.
A selected number or calculation supplies a diamond. None can
also supply the private place on the page. A list with a chosen
input requires its own number even when all the inputs are
literals. Otherwise the finished binding would appear on an arm.
Use the ordinary construction mark and ordinary completion time.

The contract walks the written inputs in order, requiring the
selected tail and the save at a whole choice, then checks
both ends of the transfer. Check the selected arm, date, supplier,
list head and index independently of the table. The reader of
the installed page has the original Rust tokens and the links.
It must distinguish a selected tail in a list from the end of
that list even on one line. Pin the compiler's two lowerings,
the line packing and the actual hover words with examples.

## Adjusted arms, waiting inputs

The replay of a let already checks a chain from the destination
back through the compiler's reborrows to the selected expression.
Use its transfers and delivery for every chosen address, including
the private destination. A final reborrow added to an else block
can take place at the close. Reusing the let receipt keeps that
date distinct from the link to the address within. The rule for
which expression owns a conversion and the general boundary for
an arm belong to core 1. No new walk for either.

An input can wait across a switch only for a later input to the
same operation. In a construction the saved local, its last use
at the checked store or repetition call and the field at that
position identify the operation. Look for the whole choice within
a later position. The earlier private address must still come
from that earlier supplier. In a call use its formal in place
of the field. On either side of the switch the ordinary loan
checks still apply.

For an address supplied by a literal string there is no borrowing
arrow. The selected literal supplies the mark before any adjustment.
Use the same delivery date when reserving the construction's place
and checking the paid mark. A later private reborrow cannot put
a mark on a closing brace.

## What starts before the first element?

Consider an edit in the first block here.

```rust
fn titles(ready: bool, red: String, blue: String) {
    let r = &red;
    let b = &blue;
    let pair = vec![if ready {
        r
    } else {
        b
    }];
    println!("{pair:?}");
}
```

* Rustc rejects inserting `let saved = blue;` above r with
  E0505. The diagnostic points at the use in the array write.
  Even an exclusive borrow there gives E0502.
* Repeating the same choice with `vec![value; 3]` permits the
  insertion. So does choosing between `vec![r]` and `vec![b]`.
  In all three versions moving blue just before printing pair is
  an error.

These observations on the pin have a common explanation.
The comma form allocates space for the array **before** reading
the first input. Its lifetime positions already have to accept
the elements to be stored. In the example both loans are issued
before allocation. The type of the chosen address must accept
both. The storage for the array in turn requires this lifetime
as long as the array is being prepared. Repetition has just its
ordinary saved inputs. The two arrays in the last version each
need only their own input type.

Record the preparation when the array has lifetime positions.
It is an input to construction, never an element or a user
variable. The evidence for the holder uses its own interval.

* The written side starts at the head. Give the storage the
  lifetime positions of the array being built, including the
  constraints of every supplier of a chosen position. The
  independent source check pulls each position back through
  the actual field. Both use the ordinary rule restricting
  each existing issue to its connected interval. This can
  connect the use of b on the other continuation with the
  array on this one. It cannot issue a borrow in an arm that
  was never entered.
* Replay must find the private destination of the checked
  allocation and its lifetime period through the array write
  until forwarding the box. Read the loans from those actual
  regions. Require the preparation at the matching head before
  the fields, and one consumption of that storage by that very
  construction. On the ordinary path the private forwarding
  and conversion to a Vec leave no room for an edit.
* At a gap in an arm use the ordinary reason for a pending
  construction. Its link can name the head even before we
  know which element will go in. Do not draw a borrowing
  arrow from an unvisited arm. The first arrow or diamond
  for an element still belongs to its supplying expression.

The forwarding step matters. Copy each lifetime position from
the input to array storage, then from that storage to the result
with the existing variance of that position. For a list of
shared references the second edge is one-way. Tying the storage
to the finished value in both directions would charge the storage
in `vec![&a].push(&b)` with the later borrow of b.
The consumer also decides whether a mutable reborrow can be
reserved. Read its mode in the same compiler classifier as other
loans. The final reservation in [play](83/give_a_point.rs) must
remain a reservation and the earlier reborrows must stay immediate.

The complete list can itself be an argument. Its input choices
still supply whole positions at the same private store. Determine
that use at the list boundary. An outer argument waiting across
that store must independently meet the waiting rule of 84.

The same boundary is important when explaining a refusal.
In `count(vec![if ready { 1 } else { 2 }])`, the input of
count is the whole list. Calling the decision part of an argument
would falsely blame a supported expression. On descent discard
the enclosing position for a decision entered as a whole list
input. On ascent stop the search for its consumer at the array
or repetition of the standard macro. A smaller choice in a
calculation inside that input still has its own consumer.

For the installed check collect every chosen list field from
the macro tokens. Recursively read its possible block tails in
the source, using the range of each labelled leg to tell which
visits contain a supplier. Require one contribution per visit
to the right field at the right head. Check the links even for
equal numbers. In a macro the opening brace of the first branch
is a date in its own right. Falling back to the end of the macro
would postpone the release in [repeat_titles](84/getting_ready.rs)
until after the very block where blue can move.

A list can itself supply one field of another list. Its completion
also says where it goes. For an arrow between two diamonds read
the result type at the sending end and count the receipt at the
receiving end. Counting both captions would give two contributions
for the one field in [combined](84/packing_supplies.rs).
