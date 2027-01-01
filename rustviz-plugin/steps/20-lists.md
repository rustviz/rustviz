# A vector from written inputs

Take `let shelf = vec![a, make_book(), b];`. A take of a is over
before the call. The book belonging to b is still there during it.
The whole shelf is available only when the list is complete. Three
arrows can tell that story. Three reads at completion cannot.

## Scope and the proposed records

Use the successful compilation, ordinary successor, edit cuts,
capacity and type rules of [whole values](13-wholes.md) and the
[construction rule](14-construction.md). Use the pinned library of
nightly-2026-05-01. Here first consider elements of the closed types
of 13. The [argument about loans](20-borrowed-lists.md) extends these
records to elements which contain references.

Recognize the resolved standard macro with any written path and
delimiter pair. Each invocation owns one bang. A written macro
nested in a vector argument can have the vector as its expansion
parent. Require written call sites all the way up through vectors
to the root. Do the same for a formatting operand, preserving the
existing delegated newline case. This leaves no way for an unknown
wrapper, even a token-preserving one, to lose its bang.

Give a construction a head, result and ordered inputs. Extend the
possible constructors by two.

* A list has one input per written element. Position is its index,
  starting at zero. A final comma supplies no input.
* Repetition has **two** inputs at every length. The first supplies
  one value of the element type. The second supplies a usize length.
  Neither position names an element in the finished vector. In
  particular, treating the length as a second element could be
  type-correct for a vector of usize.

The empty invocation keeps its [zero-input rule](15-vectors.md).
Use the existing record of a position, including its source extent,
producer or exact typed immediate, and cut. There is no expansion
into n copies in the history, the work estimate or the page. The
result has exactly one consumer. No user array, box projection or
new public call is implied by either new constructor.

## A and D1 · Two derivations of the same sequence

In typed syntax start with the outer expression. Resolve the path
and the selected arm. For repetition read both arguments of
`alloc::vec::from_elem`. For a list descend through the standard
conversion and `write_box_via_move` to the array. Check the private
allocation and the array's type and arity. Every written subtree
re-enters the ordinary expression walk, including blocks, calls,
nested products and further macro invocations. Charge an input as
in 14 and a completion on the last row of the invocation. A grouping
parenthesis on the next row does not change that date.

Independently read instructions on the actual ordinary chain.
Use expansion identity, never the location of a line of library
code or the printed word vec. In the pinned `alloc/src/macros.rs`
the nonempty list is a call chain. In **analysis MIR** its inner
intrinsic has already been lowered. Check the following evidence
for the same occurrence, in this order.

1. An associated `Box::new_uninit` with no operands returns private
   storage for `[T; N]`. The canonical user annotation belongs here.
2. Evaluate the written elements. Each non-immediate is supplied
   by its own anonymous operand. An array aggregate of exactly N
   inputs initializes the array inside that box. Check the whole
   projection through MaybeUninit, ManuallyDrop and MaybeDangling.
   This single store consumes the inputs, including scratch moves
   that carry copies. Follow each back to its own producer.
3. The filled box moves to the second private slot. The diagnostic
   item `box_assume_init_into_vec_unsafe` consumes that slot by
   move, instantiated at this T and N. Its **successful return**
   supplies the vector. See `alloc/src/boxed.rs` for the conversion.

The private slots have single lifetimes. Check their definitions,
mentions and consumers. Account for generated storage ends and
candidate drops against the actual locals. The usual tagged run
through drop elaboration still visits every candidate. A surviving
drop of any consumed scratch would be a disagreement. Unwind drops
belong to the exceptional path. There is no public edit, further
user evaluation or use of an earlier name between the array store
and the conversion. An inner list has already completed before
its parent reaches the array store. Thus one pending array suffices
there, regardless of nesting. With repetition the two actual call
operands supply the positions directly. There is no private box.

The instruction walk takes constructor, type, arity and producers
from these checks. Use HIR only for matching occurrence boundaries,
canonical annotations, order and the source of literals as in 14.
Consume saved inputs once by position. Earlier direct literals can
commute back to their source cuts under the argument of 14. The two
walks therefore give the same construction at the last written
delimiter. Induction on input prefixes proves that each move takes
the then current receipt, each copy leaves it, a later write never
changes a saved operand and each enclosing continuation gets just
one result. On assignment this is an already complete operand.
A retained replacing drop precedes installation. A discarded
vector has one whole drop even for zero length.

## B and C · What can still be used

With closed elements, neither private box introduces a local
borrow. Calls, dereferences and borrows within an input keep their
own ends. Arguments waiting for an enclosing call remain due through
the construction. In a later input block all earlier moves have
already happened. Applying the [edit test](19-answers.md) there
preserves the previous prefix and leaves the suffix with exactly
the unsupplied inputs and the enclosing continuation. This argument
alone cannot justify a vector holding a local address. Even an
empty result of `vec![&a; 0]` can keep a borrowed for rustc.

## D2, E and F · What to look for

Require the complete matched history first. Separately enumerate
the written invocations and input sites for the panel check. Match
the actual resolved expansion, kind, arity, position, operand range
and completion. Apply the [forward delivery check](14-construction.md)
including constant recognition from tokens, numbering, order, words,
source links, geometry and the unique final destination. The
drawing chooses direct arrows by scanning backwards. The reader
checks for a single uninterrupted run forwards.

For a list read the zero-based positions beside the arrows into a
fresh column or a numbered diamond. Constants written directly
are read in the source. Each other position has its own delivery,
including a result of a calculation or a block. Only the final
receipt starts a full line. A diamond supplies a type and the
outgoing role even with no named inputs.

For repetition read the value and length as **inputs to vec!**.
The receipt or outgoing diamond explains repetition once. Only
a checked constant usize licenses a numerical length. See [the rule for every element type](20-repetition.md).
On the ordinary path for String, `alloc/src/vec/spec_from_elem.rs` selects
the general implementation. In `Vec::extend_with` the loop clones
for positions before the last and the last takes the supplied
String. The page says how many are clones and leaves their
positions private. With no intervening event it can name the
variable that supplied the String. With an intervening event the
variable could have received another value, so use the input as
the description. At zero the supplied String drops there. At one there is
no clone. At a variable length explain the rule without predicting
a count. Keep the caller move or copy even at zero. The drop inside
the library has no triangle on the former owner's column. Its
receipt was taken earlier. Other types can have specialized
initialization, including zero filling and byte writes. A copy
at the caller says nothing about the number of library calls or
what a user implementation of Clone returns.

Length, move or copy, element and length roles, and the places and
dates of the marks are comparisons against separate derivations.
The meaning of the standard library operations and the English
that explains them are read once against the pinned implementation.
Checking the rendered words independently can catch changed text
but cannot prove that English premise. The usual limits on panics,
callee internals and silent calculations still apply.

### Reading the first examples

In [lists](20/lists.rs) compare the two moves on line 8 with the
two copies on line 14. The constants take positions zero and three
on the second list. Both references to points leave its receipt
alone. The only inputs to repeat, zero and copies are one
value and one length, even where the resulting length is zero.

[Waiting for a list](20/waiting_for_list.rs) gives editable cuts.
Above line 7 a has moved and b can still be read. Above line 20
compare is still waiting. A mutable borrow of old works above 24.
Above 35 the value to repeat has already moved. Above 42 the
result was empty and the old name still has no value. The [edit
tests](lists.rs) ask rustc each of those questions. [Other
inputs](20/list_inputs.rs) cover the allocation identity, uses of
the same name on either side of an assignment, ordinary calls
inside formatting, alias paths, a replacement through a pointer
and a temporary which drops.

## Count the transfers that need room

The old charge for each construction input in
[14](14-construction.md) can refuse twenty numbers or a three
by three table. It charges a variable twice for the one arrow
from its place to a position. The page says that too much
happens on one line. Rustc accepts the program and the drawing
of the twenty numbers needs only a receipt.

Use the same units for all constructions. A written literal
has no transfer. A name or a borrow already pays for its arrow
at its token. A call and a completed inner construction have
already paid for the sign that delivers their result. The
construction still costs one unit at completion. Keep the
extra input charge for a calculation or a result from a block,
assignment or update. Even a constant emerging from a block
can require a mark. All ordinary charges of operations inside
those expressions remain.

On the source side count each delivery that needs the extra
unit. At publication enumerate unmarked literals by their
confirmed extent, distinguish the producers that paid for
their transfers and charge all remaining positions. Compare
the busiest line and the decision against the unchanged
limit of sixteen. No position can disappear from the record
or from the order, count, type and literal comparisons merely
because it is free in this accounting. The independent
instruction and output size bounds are unchanged.
