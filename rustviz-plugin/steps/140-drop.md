# 140 · Taking the field and changing the field

In [`reply`](140/packs.rs), `p.item` is an Inbox with its own
destructor. Between L63 and L64 we could write

```rust
let a = &mut p.item.first;
```

We could even move `p.item`. But `let a = p.item.first;`
would get E0509. There need be no use left of `p`. What
would `Inbox::drop` be given if the first String were gone?
And how, in this case, can we explain the drop **of** that
String when the program assigns to `p.item.first` on L61?

## Rule

Keep the pin, Rust 2024 and the bounds through
[139](139-results.md). In the type rule of [13](13-wholes.md)
allow the local struct or enum to have a synchronous destructor.
Keep all other checks on the graph, including inhabitation, all
variant fields, no references inside these types, no arguments
or predicates on local data types and no asynchronous destructor.
The new test applies at every occurrence, even in a library
container, as in `custom` of [whole_limits](13/whole_limits.rs).
Keep String, Vec, Box and other library representations opaque
to field selection. Use the previous selection and pattern rules,
including the exclusions for packed fields.

Ask about the enclosing free function. The destructor is a separate
implementation item. Keep its notice. As with calls, stay on the
ordinary completions of the operation and make no statement about
what the destructor does in its body. A charge to a value includes
the drop glue for that value. We have no separate occurrence in this
body for a recursive call of the glue. A drop can itself comprise
field drops in declaration order.

## A · Two boundaries of a destruction

For each ground type obtain `Copy`, `needs_drop` and, at a local
definition, the presence of a destructor, from the compiler.
A local type with a destructor moves and needs drop. The converse
fails, for instance for an ordinary pair of Strings. Keep this
distinction in whole and field types, in both readings.

Use the previous finite tree of actual occurrences of fields
in a binding. Include the root at depth zero. Order its paths
by prefix. Two invariants suffice beyond those of the earlier
construction.

1. An initialized object with its own destructor is intact at
   every cut where an edit fits. In particular no extraction
   can leave a hole in a proper descendant. The object itself
   may move. A field of a moved object can be absent.
2. To account for a destruction, first fix its **destination**.
   At scope exit take the whole binding. For an old value
   take the written place. Traverse its remaining occurrences
   downwards, charging a present value with its own destructor
   all at once. Stop also at a terminal value, charging it
   just when it needs glue. Descend through ordinary products
   in field order. Apply the variant rule of 113 at an opened
   sum.

To see why (1) holds, induction over the history starts with
an empty place or an installation of the complete value. In
the admitted language a move leaving a hole has a path from
the selected base. Rust disallows moving a non-Copy value out
of a proper enclosing place of a type with its own destructor.
This test includes the root. Moving an ancestor transports the
entire object. A borrow and a copy leave it in place, including
in a pattern. Assignment evaluates the input before disposing
of the old contents and completing the write. In particular at
the intermediate drop of a field we have a new receipt ready.
There is no editable interval between this drop and its store.
On ordinary completion replacement reestablishes (1). So do
all the through-stores, which leave no hole. No reference held
in the resulting object can extend the lifetime of a field
loan, by the ground type restriction.

For (2), let `d` be the destination. For every full occurrence
`p` under `d` whose type has its own destructor, or which is
terminal and needs drop, charge `p` iff no strict prefix of `p`
**at or below `d`** has a destructor. These paths are incomparable.
The rule is equivalent to traversal by induction on the subtree.
A present destructor at `d` covers every descendant, even when
there is no child with glue. It cannot be partial by (1).
An absent subtree needs nothing. For an ordinary product,
the subtrees of the immediate children partition both the
remaining fields and the possible charges. This also holds
when the product itself is partial. The test for zero remaining
obligations may count both an object and its nested candidates.
Only zero is used. Positivity is equivalent to the existence
of a first present charge by (1). In a sum with its own
destructor no arm can extract a non-Copy component. Its intact
destruction uses the whole account, even on an empty variant.
For partial moves from an ordinary sum keep the private
discriminant cases. On each, apply the product induction
inside the selected variant. A component with a destructor can
itself move or remain. In [`both`](140/handles.rs) the three
lists consist respectively of a Message, a Note, and nothing.
Note has just one `u8` field. Stopping only at leaves would
miss its charge.

This fixes both occurrences in `reply`. The old String, on
the path starting at `p.item.first`, is due on L61. The
enclosing object, with its original receipt and its new
contents, is due at the brace. The second account contains
the Inbox once. In [`uninit`](140/layers.rs) replacing a whole
Page has a charge on just one arrival. Replacing its right
field immediately afterwards has a charge on both. One column
can show both operations. Only the actual destination decides
where to start.

## B and C · Edits and loans

Add to the existing test for a move out of an owned field
the absence of a strict enclosing destructor. Necessity
is the rule for an illegal move out of a type implementing
Drop. For sufficiency follow the path. Every descent to
the operand now crosses an ordinary product or the permitted
selection of a variant. The operand itself moves as a whole.
Thus this added rule is exhausted before asking about
initialization, future demands and incompatible loans as
before. The added local can have its own destructor. Its normal
drop cannot use the old place or its loans, because the type
is ground. On every arriving visit it owns the value that left
that place. This also accounts for the new line at a join.

The argument for reads by shared borrow, for copies, for
exclusive borrows and for assignment is unchanged. Each
requires the earlier initialization or parent test appropriate
to that edit. Assignment to a field of an object with its
own destructor drops exactly what (2) requires, and cannot
make an unavailable parent into an initialized one. Validity
of a borrow still includes conflicts with the later whole
destruction. In [`newer`](140/seals.rs) the loan of `f.text`
can remain across replacement of `f.name`. The two field paths
are disjoint even though the enclosing File has a destructor.
Drop of the File itself or its move to `keep` concerns the
whole. The earlier lifetime, conflict and end rules use these
places. No new source of a loan is hidden inside the type.

## D · An instruction without an initialization index

As before match receipts and demands on the normal MIR walks.
At a destruction, independently gather the covered units of
the remaining value under each retained Drop in the elaborated
code. The root case for its own destructor must cover the
whole, and the unit check inside a product stops at a
destructor. Reject missing, repeated, overlapping or out-of-order
payments. The private variant comparisons of 113 use this
same rule on each answer. Compare the history, down to the
receipts of the units and the actual visits, with the one
from source.

Take particular care with `MoveData`. On this pin
`move_path_for` in `rustc_mir_dataflow/src/move_paths/builder.rs`
stops at a destructor. Beyond it even a **write** can have no
initialization index. For example both the load and the
assignment in [`plain`](140/seals.rs) concern a Copy field.
At the assignment no bit distinguishes these two operations.

For the direct product selections in the census, record
the first object with a destructor along the projection path.
For a strict descendant use the initialized state of that
object at the tracked prefix. Induction on the path justifies
the choice. Once the projection stops the parent of every
further projection remains that first object. A retiring
field between drop and installation has no bit of its own.
Continue to check both the ordinary union and the separate
incoming edges. Keep the actual receipts distinct, including
at the write.

Independently enumerate the destinations of assignments
and successful call returns on this walk. For a direct write
strictly inside such an object, require that move-path lookup
returns exactly its tracked prefix and that the instruction
has no initialization index. Add an obligation for the exact
instruction position, slot and projected path. Every such
field write needs one of these obligations and consumes it.
All must be consumed. Elsewhere still require the exact index
for each tracked installation and compare all the compiler's
initialization bits. Thus a missing index by itself never
authorizes a write. Calling the same operation a copy would
leave the obligation open.

## E and F · What the heading says

A field column still states the type of the selected field.
For a non-Copy field behind an owning destructor, name the
closest such object in the reason that one cannot move it out.
The reason concerns extraction. A field under a reference
keeps the earlier reason about going through the reference.
On an assignment the payment has the destination of that
assignment even on a single collapsed column. At mixed exits
and replacements, only for **naming** expand a paid destructor
to the leaves of its subtree. By (1) these have the same
support. Apply [the bounded naming rule](140-target.md) to
the result. This either names the object or puts it under a
larger complete name within the destination. It cannot split
that object into apparently independent payments or climb
out of a field assignment.

The reader starts from the actual types of the projections,
checks the closest proper prefix with a destructor and checks
extraction answers from this prefix independently. At each
member follow all installations, changes, holes and exits,
requiring a charge exactly when the member is due and the
depth of that prefix is strictly less than the depth of the
destination, or the prefix is absent. A whole with its own
destructor has its ordinary root charge instead of field
charges. These tests are (1) and (2) read in the other order.
They determine the complete ordered lists again. The reader
can now expand a permitted name from the written destination,
compare supports, positions and words, and recover the exact
heading and its source. No fact about whether the destructor
actually runs in a particular execution follows.
