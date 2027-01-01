# What changed when I wrote through r?

```rust
fn reset(mut s: String) {
    let r = &mut s;
    *r = give(r);
}
```

In [reset](18/filling.rs), the call may change s. When it
returns, Rust drops the String then in s, installs the result
and eventually drops that result. There is one installation of s
in the borrow checker's account of **variables**, at entry. Even
between the replacing drop and the store, its move path is
initialized. Which String was dropped cannot be recovered from
that fact.

We need two reaching definitions. A **receipt** answers which
installation of a variable is still available. A **version**
answers what we last learned about the contents of a ground
place. A transfer of an address can change its holder without
changing the version. A store through that address changes the
version without changing either the owner's or the holder's
receipt. A call may force a new description even if the program
would in fact leave the contents alone.

## Which programs?

Extend [17](17-reborrows.md), on the same single normal path.
Take T from the sized, reference-free values of [13](13-wholes.md)
with the extensions of 14 and 15. A place for this step is
exactly `*r` for a name r with type `&T` or `&mut T`. Require
one built-in dereference of that name, with no coercion of the
base, user operation, field, subscript or further projection.
Grouping is allowed round either the name or the whole
expression. The earlier reborrow forms retain their own rule.

* Read this place by value exactly for Copy T. Allow the same
  consumers as for a named copy, including a field of a value
  being built, a primitive calculation, a call argument, a
  discard and a return.
* Allow `*r = e` for `r: &mut T`. The mutability of the binding
  r does not matter. For `+=`, `-=`, `*=`, `/=` and `%=` require
  the primitive operation of [9](9-operators.md). Keep the
  exclusion on block right sides of assignments.
* Add the inherent `String::push` with one char to the method
  rule of [16](16-exclusive.md). As for `push_str`, identify
  the method, receiver, argument type and actual adjustments.
  Make no inference about the subsequent length.

Thus the dereference of a Box as a place and a call that
returns an address both remain outside. An expression block
giving a mutable reference receives its own notice. The
signature, source, type, temporary and size restrictions of the
previous steps still apply. Charge a written indirect access at
the token of its base. A compound target contributes once.

## A · A value and its location

Index events by evaluation order. For each reference receipt p,
write R(p) for a root. Give each reference parameter its own
external root, labelled by its entry, and each ground declaration
its own local root. A direct address of x has root x. An address
of `*r` has the root of the receipt used for r. Copies, moves,
weakening and the private forwarding steps transmit the root
unchanged. We need no location for a string literal used as
`&str`. External roots identify routes into the caller. In
particular two shared inputs need not designate different
objects. No write in this language proceeds through either one.

R is a function. A use selects one visible declaration and one
reaching receipt. By 17 each supplier chain ends in an input or
direct address, with at most one installation for each pointer.
Every step above follows an earlier supplier. An old receipt can
still answer this question after that name goes out of scope.
No operation forms an address by selecting between objects or
retrieves one from a ground value.

Write V(a) for the latest version of a ground root a,
initially defined for inputs by their entry indices. Each
observation records (a, V(a)) **before** the operation. Interpret
the following equations on successful completion.

| Operation at i | Observation and effect |
|---|---|
| Direct installation of x | V(x) becomes i. |
| Direct copy or move from x, or drop of x | Observe x. A move or drop clears the version. |
| Read `*r` using receipt p | Observe R(p). Supply a copy of those contents. |
| Replace `*r` | Observe R(p). Pay for the old destruction if due. The store i makes V(R(p)) equal i. |
| Call at i | Collect the effective mutable arguments in parameter order and observe their roots together. For each such a set V(a) to i, meaning “contents on return”. |

A direct read or drop has its receipt as its implicit version
unless a separate observation says otherwise. The two indices
may diverge any number of times. At a projected replacement the
drop and store name the same old version. Between them the value need no
longer exist. Only the installation, including a possible private
tuple assembly from ready inputs, can follow on this path.
No observation of a still available old value is licensed at
the intermediate point.

For the call rule use the final permission supplied to each
argument. In particular an initial mutable borrow weakened to
a shared argument does not grant a write to the callee. By
activation, two arguments granting mutable access cannot use
the same local root. Deriving a second such argument requires
an incompatible access through a common supplier or moving
a receipt still needed by the first. The same reasoning applies
to descendants of a single external input. The rules concern
the caller's operations and what its references permit. They do
not count instructions in the callee, or assert a physical change
of bits.

These equations maintain the asserted meanings by induction.
Direct operations are those of the previous steps. A successful
indirect read needs the receipt but spends neither pointer nor
pointee. An indirect assignment evaluates its source first.
Consequently even when its source uses r, the replacement
observes the state **after** evaluation. No operation following
the pointer can reinitialize r or its owner in the shallow
account. The new result occupies exactly the place selected by
R. The only other write access that can reach such a place is
an effective mutable argument, covered by the last case. A
returned ground value is a separate operand. A version is local
to its root, so the result of `give` and the contents left in
s by `give` remain distinct even with one call index.

In [through](18/through.rs), `twice` consequently has two
projected drops followed by a direct exit drop. The intermediate
close of q destroys no String. In `same_name`, the source
spelling x means the inner x while the referent of r is still
the outer x. In `ticket`, a move is required and no destruction
is due.

## C · Which loan is needed?

Retain the characterization by paths of suppliers in 17. Count
as uses of a reference each copy through it, each store
through it and the preceding replacing drop when present. A
compound assignment uses it for the implicit read and the
store. These requirements include *future destinations*. In
`*r = f({ ... })` a statement break in the argument can still
have a future use of r even though the left side occurs earlier
in the text.

For necessity, a dereference uses the initialized base of its
place, also in destination position. The address must survive
to this use. The same assignment and reborrow edges as in 17
propagate demand back to each supplier. For sufficiency, neither
a copy of a ground value nor a write to one carries a new
reference forward. The new operations introduce no fresh loan,
assignment of a pointer, region-bearing aggregate or use by a
later destructor of such a pointer. The replacing drop uses the
same address as the store. The failure path can install the
saved replacement during unwinding. It adds no use beyond a
break on the normal path that was not already required by the
normal store. The earlier argument exhausts all remaining
seeds. As before, intersect demand with issue and actual place
kills. The last observation through a pointer can end its loan
without changing the stored value of that pointer.

## B · One edit at a break

Apply the visibility, typing and single-edit conditions of 17.
Use a fresh named destination in a value question. A wildcard
may leave the place unread. Require the base to be full and its
derivation extendible to this point. Test the proposed access
against the restrictions on that **place**, regardless of how
long the original owner remains restricted.

| Proposed edit | Additional conditions |
|---|---|
| `let t = *r;` | T is Copy and there is no active exclusive loan on `*r`. |
| `*r = fresh();` | r has mutable reference type and there is no loan on `*r`, including a reservation. |
| `*r += 1;` at a suitable primitive type | Same as the preceding store. |

The supplier is independent and well typed. No proposed use
extends past the statement. The copy has the same read
conflicts as a short shared borrow through the pointer. A direct
read cannot move a non-Copy value out of `*r`. An operation
such as `std::mem::take(r)` replaces the value. It is a call
with its own effect on the object.
The store requires exclusive access but leaves both
initializations and all needed address paths available. The
fresh ground replacement and its possible destruction add no
region requirement. A primitive update also reads its target.
With an independent operand, exclusive access suffices for that
read too. This proves both directions for the new questions.
The separate shallow-reassignment and move questions for r
itself remain as in 17.

To decide whether a dormant loan can extend, count each new
access in the prefix. Reading through the parent obstructs an
exclusive child. A replacing drop, or the store in its absence,
obstructs both kinds. An update reads *after* its right operand,
then writes. A mutable child can fail already at the implicit
read. A shared child can fail at the write. No reservation
precedes the right operand of a primitive update. Thus with
`let q = &mut *r;` the statement `*r += *q;` succeeds, while
`*r = *r + *q;` fails. With a shared child the latter succeeds
too. The two access dates explain the difference between
`before` and `after` in [stars](18/stars.rs).

In [chain](18/sequence.rs) insert a copy into a fresh name at
each indicated break, keeping all later statements in place.

| Before | Can copy x | Can copy `*r` | Can copy `*q` |
|---|---|---|---|
| `*q = 5;` | no | no | yes |
| `*r += 1;` | no | yes | yes |
| `let z = x;` | yes | yes | no |
| `let w = z;` | yes | no | no |

The second row admits a new use of q even though the original
loan has already ended. The third crosses the update. The fourth
also crosses the read of x. An unusable value in a mutable
reference **binding** does not preclude assigning a fresh one.

## D1 · A second account from the instructions

Use the pinned compiler of [1](1-membership.md), edition 2024.
The source interpreter applies A directly. For a named assignment
the existing slot determines whether a replacement is due.
For a projected assignment the referent must already exist, and
its ground type determines the obligation. Keep the explicit
order of the primitive and construction cases. In particular the
compiler assembles a tuple from its ready operands *after* the
replacing drop. A constructed Option is ready *before* that drop.
See [filling](18/filling.rs).

The instruction reader receives neither a proposed list of uses
nor an alias map. The following checks supplement those of 17.

1. **Places.** Recognize a direct local or one `Deref` of a
   named reference. Recover the inner type from the base's MIR
   declaration. Require mutable access at a destination or
   replacing drop, and Copy at a projected value operand.
   Reborrowing through a temporary, extracting a checked arithmetic
   result and the compiler's private format places retain their
   own, separate recognition rules. None can pay for a source
   read through a pointer.
2. **Dates.** In an independent visit to the body list the
   written dereferences. Subtract assignment targets and address
   operands by expression identity. A projected copy must match
   one remaining base token of the right declaration in the
   operand span. Consume it once. For the date of this copy take
   the last row of the base expression in HIR. The source walk
   takes the last token left on removing grouping round the
   **dereference**. The two agree because `*` has a single operand
   and no closing token. Independently [count parentheses from the
   star](delivery-proof.md) before publication.
   Match destinations by their
   complete places and inside-out completion order. Recognize
   arithmetic groups with their actual result type, checking all
   guard constants, repeated operands and scratch uses as in 9.
   An implicit target operand in such a group must be a copy of
   the exact eventual destination. Charge it after the right
   operand. Earlier guard inspections of this same place add no
   source occurrence. No user effect or break separates them.
3. **Two effects at one instruction.** In `let n = *q;` the
   copy can initialize n in the very instruction that last uses
   q. This remains true for a tail with that destination.
   Compare the source's initializer rule with equality of the
   actual instruction positions. Record the receiving slot in
   this case. A written `n = *q;` instead reads to a temporary,
   then stores. Both orders have a read followed by a receipt.
   Only the second can have an intervening loan end. As before,
   an edit at a unit tail can insert a semicolon and intercept
   delivery to an as yet invisible binding.
4. **Destruction and initialization.** Match a retained drop
   with the very same dereference in the elaborated body. Check
   the successful installation and the duplicate store on the
   unwind edge, when present. Only the former supplies a new
   version here. At every step compare the named roots with
   `MaybeUninitializedPlaces` and `EverInitializedPlaces`.
   A projected access requires the reaching receipt of the
   pointer. No move path through that reference records a
   replacement of the owner. Thus a shallow move, a second
   pointer receipt or a missing old destruction could not
   silently implement an indirect store.
5. **Contents.** Carry the addressed root in the instruction
   reader's reference values from entry and actual `Ref`
   operations through its transfers. Collect mutable inputs at
   the actual call from the final arguments, in order. Replay
   the sequence of ground definitions, consulting these
   independently derived addresses and grants at each projected
   access and call. Compare the full tables of observations and
   grants with A, including the direct reads and drops of changed
   contents.
6. **Demand.** Check the loan sets on both sides of the
   instructions, the lifetime edges to each carrier and its
   future uses. Compare all public demands, permissions, ends
   and first conflicts. In particular the read and write of a
   primitive update can witness different conflicts even when
   the instructions for checks are omitted.

For the first conflict use the
[trail search of 17](17-reborrows.md#the-first-conflict-on-a-trail).
The new activities all have a single base and one projection.
In the compiler table, reading there conflicts with an active
mutable borrow of the same place. Taking a shared address does
the same. The replacing drop and installation also conflict
with a shared issue. A plain read through r does not conflict
with a loan based on a different local. The earlier links of
r's trail account for those other places. At the chosen point
require the matched load, drop or store of the same pointer
receipt. A necessary replacing drop must precede the store and
supply a conflict of its own. For updates, compare the load
with the [first use of the left operand](9-operators.md#which-instructions)
even when it is in a check. Require the same target for the
store of the computed result. The earlier read and the later
store can now account for different obstructions on the same
visible update.

In [twice](18/through.rs) the old child is still named by q.
Take away only the compiler entry for the replacing drop through
r. The store is still a conflict, but is too late. Replay must
stop. In the driver tests compare all five primitive updates of
a signed, unsigned and floating target, direct and through a
pointer, after both kinds of loan and under both settings of
overflow checks.

By induction on the ordinary instruction path, after each
complete group the two accounts now agree on the next operands,
the shallow states and their identities, the versions and the
obligations still open. A silent instruction must justify its
silence under the existing instruction rules. Earlier scalar
copies without a mark still need the stability check of 9 and
16. In particular, to change a pending x through a new mutable
pointer one must first expose x to a mutable borrower. There
is no pre-existing address usable for that purpose across a
direct read of x. Copies through pointers are always dated.
Each extra walk is bounded by the place, use and loan budgets
of 17. A version table requires at most one entry per slot,
event or argument. No path enumeration over aliases is needed.

## D2 · Reading the page

### When can one mark also tell the end?

On line 9 of [compare](18/compare.rs), the call first borrows
`*score` immutably. Its next input is a copy through score.
The two arrows occupy separate heights. The first arrow and
dot also account for the end of the borrow at return. On
lines 18 and 23 the text of the call is identical. Only on 18
does copying through q end a different loan before the return.
That end needs a mark between the inputs and the return.

Extend the [final run rule](11-calls.md). Take a loan issued
as a direct argument i and ending at completion j. A single
mark can cover both ends precisely under these conditions.

* Every event in `[i,j)` contributes one nonmoving arrow **from
  a column to this call** on the return row.
* No loan ends after an event of this run and before j. Count
  even an end caused by the last input. Ends at j are simultaneous.
* There is no intervening break or block close. For a mutable
  loan keep the [stricter rule of 16](16-exclusive.md) that
  `j = i + 1`.

The writer walks the consecutive marks backwards, allowing
only the other ends at j after them. Check their event numbers
against the whole run. A silent operation breaks consecutiveness
of numbers, a separate release breaks consecutiveness of arrows.
Conversely every such input contributes exactly one arrow before
grouping. Supplying a constant to this call adds no mark. A
contribution to a construction would also require a construction
event before this call. Thus no other mark can intervene under
these conditions. The restriction on each column runs through
the last input, even when that input is on a different column.

The [page reader](../src/steps/audit/contract/loans.rs) takes the
operand numbers of the call in order. Require the entire interval,
and check the independently derived transfer of each operand for
the stated endpoints, row and mode. Check all loan ends against
the half-open interval. This last premise followed from the
operand rule in 11. Here a copy through q can use up the last
demand on q even though the call receives only an integer.
For a result passed directly to another call, the endpoints,
other inputs, row and [intervening cuts](19-arrows.md) determine
whether the only input arrow can meet that result. Both arrows
must be between calls. Neither
test requires a second classification of expression forms.

### Reading through a pointer

The star belongs to a dot on the pointer's column. It selects
the contents reached on that **use**. The arrow into a starred
dot therefore carries a ground value. The pointer survives.
A triangle at the same dot accounts for the old value's
destruction. As in 13, the obligation is to drop a whole of
this type. It says nothing about which variant is present or
which destructors a particular execution will call. A move
without a drop has no triangle. The heading
distinguishes the transfer rule for the pointer from the answer
about copying its pointee. It has no program point. “\*r is
an i32, so reading it makes a copy” describes what follows from
a successful read. To ask whether that read is permitted, use a
line at the chosen break. For instance in `let q = &mut *r;`
followed by `*q = 0;` the type still describes a copy, but
before the write only q permits it.

Follow the receiving arrows to recover the supplier of each
pointer, stopping at an input or an address of a ground slot.
In this walk ignore arrows into stars. This is a functional
relation by A. Follow the links from a starred access to the
written base and, when local, the actual ground declaration.
A shadow can change the spelling's current meaning without
changing that destination. For an external root report what the
pointer points to. There is no column for the caller's object.

In [copy_out](18/copy_out.rs) compare the copy into n with the
one into the parameter y in [later](18/sequence.rs). The arrow
to n and its two dots precede release. For y, the starred read
and the receiving dot have each other's links, with the release
between them.

For a copy between stars, read the arrow in the same way
as any other copy. In [swap](19/swap.rs) the three steps go
from a to t, from b to a, then from t to b. A star selects the
referent on **that** end. In `local` the middle arrow has four
links, to the two occurrences and both ground declarations.
The arrow and both dots tell the same sentence. Its event is
the load. The receiving dot also dates the store, including
any loss at that store, as in `change`.

Here is the criterion for that middle arrow. Require different
columns and no end between read and write. A dereference in
this position is a whole copy. Thus no old destructor is due.
The right operand has no block or other effect between the
load and the store. The consumer requires adjacent operations
on one display row. There is no break between them. Without
an intervening end we can put the two dots at one height.
Direction recovers their order. A loan ending at the store
still gets its mark below both.

In `last`, or on line 18 of [stars](18/stars.rs), writing
through the parent requires the end of the child's loan after
the read. Identifying the two heights would leave no place
for that end. And `*a = *a` needs two stars on one column.
The read and write can have different consequences even there.
An earlier shared child could survive the read but would be
lost at the write. In both cases use separate heights and the
two links. The reader computes the exception from the slots
of the load and store and the ends due after the load. It
checks both dots in either case and requires exactly one thin
arrow in the first case above.

A call cannot share a sign with its last input across a release.
A compound target has a starred read and a starred installation. Hover over
each in [stars](18/stars.rs). The host measures the whole dot
groups on that row when placing a tooltip, including both stars.
It tries positions clear of these groups and the highlighted
code. This last part of the reading requires space in the
viewport. If all these exclusions cannot fit, the links take
priority.

The third reader takes its obligations from the independently
replayed path. Reconstruct the address of each supplier by
following transfers afresh. Recompute the latest version of each
object, the call grants and the entries required in both tables.
Classify each dot by the actual event and column that it pays
for. Check the star's strokes relative to its centre and check
the triangle separately. Neither a neighbouring dot nor a
release sharing a date can stand in for it. Require the same
source roles and links in each occurrence of a transfer and the
full order of the effects, using the checked simultaneous
receipt rule above.

The [excerpt rule](15-excerpts.md) applies to these incidences
before placement. In [two_stars](18/two_stars.rs) there is no
arrow from source to target. The loan of x ends immediately
after the read. The saved read and its subsequent write each
address *both* pointers. Following these links, then
the identity of each address, reaches both ground variables.
Keeping just y therefore retains all four columns in `keep`.
All four disappear together in `omit`.

### Which lines wait for the write?

In [replace](18/last_write.rs), while computing the right operand
it is still possible to use `old`. That use would extend a shared
reborrow, compatible with reading through r. It would not extend
as far as the store. Meanwhile `&price` would conflict with the
exclusive borrow needed to perform the store. Right after the
assignment the two answers are reversed.

Apply the [row criterion](delivery-proof.md) to each affected
column separately. A write through r requires r through the
evaluation of its right side. A replacing drop precedes the
store without an intervening operand. The read for an update
follows the right side too. Thus any loss at the drop, the
implicit read or the write can be displayed too early at the
store dot. So can the end of each loan needed to reach that
place. Use the interval from that dot through the enclosing
statement for each such change. The write installs no pointer
and on its own cannot change the line of r. In `waiting` the
change on r comes from the end of a loan through it, despite
the fixed binding.

In [through](18/store_tracks.rs) the triangle on line 8 is a
stop for `old`, even though the dot is on p. The end of the loan
on the next track does not start a new source row. The first row
that could justify dashes below the triangle is line 9. Even
there `(title(), { let _ = &old; }).0` works as the right operand.
After the semicolon the same use fails with E0506. In `update`
there is no triangle. The second star on line 16 dates the
conflict. The [test](page/stops.rs) checks the full stroke
above each stop and the faded dashes from there to the end
of the statement, including the first track interval.

In `read_first` the copy through r has already taken place
above line 40. The outer parenthesis merely closes a group.
In `read_later` compare lines 46 and 47. At the first break
the value supplied is an address. The copy still needs it.
At the second it is the integer. Using that integer cannot
extend a loan. Thus at 46 only a shared borrow of `price`
works and at 47 either works. With `&mut price` neither works
at 53 and both work at 54. The [test](page/inside.rs) pairs
the supplied operand with a short borrow and projects it
back for the original consumer. This keeps the required
use of the address in the first case and carries only a
ground value forward in the second.

## E and F · Accounting in both directions

Classify each new obligation by its consumer. A load contributes
one dated read on the pointer. For a simple transfer this is the
source dot of the arrow. For a field it is the contribution
under the construction rule of 14. A calculation, an unkept
copy or a separately saved read has its own dot. A store
contributes the receiving dot for the corresponding ground
value, with the associated drop exactly when required. Granting
a callee write access contributes the borrow and its end under
16 and 17. Updating the description of unknown contents at that
call creates no extra assertion of a store. These cases exhaust
the additional effects. They leave the previous requirements for
all other receipts, uses, closes and gaps intact.

Conversely a star has to be accounted for by exactly one such
access. To decode it, read the direction, words, participants,
source links and destruction mark. In the exceptional case of a
saved copy match the read and receipt using their two sites.
An ordinary release records the end of a restriction. It cannot
supply an operand. Thus one can recover each public transfer,
its place, order and drop obligation, and follow the changes to
each object's last known contents. The permission to take a
copy comes from the heading together with the line at a break.
The line states whether one can use the current pointer.
For a mutable binding lent through its dereference it also
distinguishes reassignment from a write to the referent. The
underlying loan checks still distinguish a reservation from
activation. An explanation of why an earlier reference is
unusable can truthfully say “borrowed mutably” for either
obstruction. No outcome inside a call, private scratch index
or numeric event identity is required of the student.
