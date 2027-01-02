# Why would braces change a borrow?

Suppose add takes a mutable reference and a number.

```rust
add(r,   { /* can I read *r here? */ 1 });
add({r}, { /* can I read *r here? */ 1 });
```

At the first break, yes. At the second, no. In both calls r
keeps its value and rustc has a reservation. The difference
is **which place** the reservation protects. The braces interpose
a temporary. To fill it, Rust has already taken an exclusive
borrow through r. See [braces](19/braces.rs).

The opposite surprise is a source with an extra `&` and no
new restriction. For a shared r, `let q = &*r;` leaves two
readers of the same value. For a mutable r it adds a restriction
on `*r`. Compare [the two last uses](19/same_place.rs).
An account that counts ampersands, one that counts references
and one that counts borrow instructions would all be wrong.

## Which functions?

Extend [18](18-dereference.md), on the same single, normal path.
Preserve one installation per reference binding, including entry.
T is an admitted ground type. Keep the existing allowance for
`&str` and the exclusion of unsized loads and stores.

* Admit `&*q` for a shared q. It can fill a binding or supply
  an argument. The dereference is built in and the target type
  is unchanged.
* For the same standard methods, admit the receiver q of
  reference type, the written place `(*q)` or an admitted
  address of a place, as in `(&mut *q)`. Require the resolved
  function, its instantiated signature and exactly the ordered
  adjustments to the receiver. This includes `String` and `Vec`
  length, String cloning and the existing push methods. A push
  needs mutable access. Keep conversions through traits outside.
  See [receivers](19/receivers.rs).
* In the formatting lesson, allow the name of a mutable pointer
  wherever the selected formatter accepts its type. Keep the
  grammar of [12](12-formatting.md) and [15](15-printing.md),
  including the separate type requirement for counts. In
  [speak](19/speak.rs), `println!("{r}")` uses the name r.
  Printing an expression like `*r` is a different extension.
* A block can supply a mutable reference. Its tail supplies the
  same mutable reference type. Any adjustment on the block
  itself dereferences the temporary and borrows again, at the
  same type. At a let require this last, immediate reborrow.
  A reservation can only end in an argument to a call. Further
  blocks use this rule recursively. As before, a discarded
  address, assignment from a block and a reference result
  of a function are outside. An unadjusted pointer name can
  itself be discarded.

As throughout, apply the source, size, signature and instruction
conditions to each function. The compiler is the pinned nightly
of [1](1-membership.md) with edition 2024. Compiler paths below
are relative to its `compiler` directory.

## A · Three identities of a pointer

Distinguish the **origin**, the **operand** and the **base**
of a reborrow. The origin identifies an input, a literal or
the last public loan in the supplier chain. An operand identifies
a particular evaluation supplying a value. A base identifies a
particular storage location, possibly private. Thus a move from
a name can start a new operand while preserving its origin. Two
copies of the same address sent to a call are distinct operands.
A single operand can travel through several private bases.

Start with the value induction of 18. At a borrow, form the
place before taking the address. At a built-in dereference the
place is the referent, with the address read from the particular
receipt or temporary. No load of a T has occurred. At a borrow
through a shared pointer, rustc's `ignore_borrow` in
`rustc_borrowck/src/place_ext.rs` omits the issue. Our base
is a local place of shared reference type, with one dereference
and no thread-local exception. Moving or replacing the *slot*
cannot invalidate this new address. It could equally have been
obtained from a copy. The new value does require the original
supplier. Carry that origin without extending the list of issues.
The HIR case with a written address or method receiver has its
own label so that the two names of the same referent can be
explained. A bare shared name still has its copy rule, including
the type-directed reborrow proved in [10](10-shared.md).

A method's receiver is argument zero. A named place or a
written dereference can supply the place for the autoref
directly. A written address needs a temporary containing that
address. Thus `(&mut s).len()` borrows s mutably and delivers
a shared address. The shared reborrow is through the temporary.
In `(&s).len()` the reborrow through the temporary creates no
issue, and the original borrow of s is shared. In both cases
the callee receives an immutable reference. The formal alone
would miss the difference.

At a borrow through a mutable pointer, retain a fresh issue on
the dereferenced place. It has its own mode and its own base.
The previous supplier is a parent. If the base is named, this
starts a new operand with this issue as public origin. If it is
a private temporary, append the new issue to the current
operand's path. This is why the key for private steps must be
an operand, even in the absence of any public loan.

Here are the mutable cases in [handoffs](19/handoffs.rs), with
a private name t for the result of the block. The declaration
of q precedes its initializer on the page. Its receipt dates
from the installation.

| Let | Filling t at the tail | After the block closes |
|---|---|---|
| `let q = {r};` | Move r into t. | Install a reborrow through t in q. |
| `let q: &mut T = {r};` | Reborrow through r into t. | Install a reborrow through t in q. |
| `let q = {&mut *r};` | Borrow through r into t. | Install a reborrow through t in q. |

The type checker can supply another reborrow of an explicit
address. Interpret each adjustment in its actual order.
A place expression can be used directly. A block is a
value expression. To dereference its result the builder needs a
temporary (`rustc_mir_build/src/builder/expr/as_place.rs`).
The block fills that place, finishes its local destructions and
ends its local storage before the enclosing borrow uses the
temporary (`expr/into.rs`). The initializer's inspection follows
the actual installation. For nested blocks, give each adjusted
block its own destination and apply the induction first to its
tail. An unadjusted block still passes down its destination.
This derives the order across an arbitrary sequence of closes.

Finally, the address in a formatting argument is the address
**of r**. In particular its outer type can be `&&mut T`.
Only that outer reference travels by shared copy. The maker
for `&mut T` receives it without spending r or giving the call
an exclusive input. A call of a mutating method, on the other
hand, has the grant and new version of 18. The distinction
concerns the capabilities passed by this call. It predicts
neither mutations of the interior by shared access nor a
specific result inside the callee.

## C · Which loans are still needed?

At an instruction cut, let each carrier contribute its chain
of issues, including private ones, whenever the carrier is
already defined and has a use at or beyond the cut. Keep an
issue only while its own base survives. Take the union. For a
formatting argument add both the shared loan of the slot and
the chain of its contents up to the sink, and keep the private
package obligations of 12. This gives exactly the live loans
just before the next effect, after early region exits.

For inclusion in rustc's set, follow demand backwards from
each witness. Each copy or move includes the destination's
region demand in the source's. Each reborrow has a specific
outlives edge from the pointer's region to the new borrow's
region, followed by a transfer to the destination region.
This holds even on a shared base without an issue. A private
base may die between two such uses. The region path remains.
A formatting address demands the outer and inner regions in
order. Each survives the tuple transfer and field selection.
The maker takes both into its record. The same argument from
15 applies when the inner reference is mutable. Its target
mentions no further region. So each contributing loan has
demand at the cut. Its generation has happened and the only
possible intervening kill would be the end of its own base.
A conflicting access on a path still needed by an actual
use would have been refused by the compiler.

Conversely, trace demand from a live issue to a seed as in
[17](17-reborrows.md). The added shared edges have one input
and one output each. A receiver argument has a fresh region
and a ground result. The private references of a block have
one producer and one consuming reborrow each. They cannot
escape by a second use, a destructor, another argument or a
function result. The unchanged package rule accounts even
for a formatting slot used more than once. Thus on every
additional path there is a current carrier with a later use
or a demand inside a checked package. A still live issue
cannot have lost its base.

Apply the same reasoning immediately after the primary
effect. Add any new issue, and apply the effect's own kills.
The time between the last demand and the next early exit
matters for interpreting a last read. In particular an
inspection can be the only remaining use of a just installed
pointer. In `inner` the restriction on `*r` ends at r's
storage death. The original loan on x reaches the installation
of q and then the store through q. In `local` in
[braces](19/braces.rs) the same split precedes the call.
Ending the restriction at one link leaves its ancestors on
the path.

Now project to a statement break. Within an argument list,
a completed reference argument waiting for the call is a
witness. In a mutable let there is no statement position
between its non-unit tail and the outer reborrow. In a
formatting invocation there is none between the address and
the sink. At every offered break, the named holders and
waiting arguments therefore account for all restrictions
on named places. Preserve the identities of distinct keepers
even where their contributions overlap.

### Overlap at a reservation

Consider `let r = &v; v.push(r.len());`. A break before push
cannot accept `&mut v`, but the receiver of push reserves
exactly that place. Here are the three dates that explain why.
At reservation r still carries an earlier shared loan of v.
A copy of r takes it through the inner call to len. At
activation of the outer call, that loan has ended. The
reservation can coexist with a reader. The active mutable
borrow cannot. Nothing here grants an immediate mutable
borrow at the break.

More precisely, consider the cut immediately **before** a
public reservation of P. In this fragment P is either a
named owner or one dereference of a named mutable pointer.
Take the earlier live issues on P. Each is shared, since an
active exclusive loan conflicts even with the reservation.
Each must leave the live set before activation. The pending
call needs the same base up to that instruction, so storage
death cannot be the reason. An earlier saved argument could
only be waiting for this call or an enclosing one. Its use
would reach at least the activation. A formatter cannot
contain this reservation among its operands. A private block
result cannot wait across this cut either. Between producing
the address and installing it there are only closes, private
adjustments and the installation. An address supplied instead
to a call has the argument rule above.

Thus the witnesses at this cut are exactly the installed
shared references to P with a use still to come. A copy
may be used after the name it came from has had its last
use. A result can require several inputs at once. Count
the names of installed receipts and the distinct issues
separately. In [two and copied](19/activation.rs) there are
two names in each case but respectively two loans and one.
In [add](113/two_borrows.rs), only p keeps c borrowed
at the reservation. Either input to larger can supply p,
so both loans of c must last until the read of `*p`.
In [in_argument](19/earlier.rs), q is installed
later and the shared loan lasts beyond r's last use. This
is why the sentence dates the **end of the loan**.

## B · What if I used this name here?

Keep the single independent edits of 17 and 18, at the
declared types, with the bindings, adjustments and later
program otherwise unchanged. A question about borrowing
through `q: &mut T` asks for the same T. Converting the result
to `&mut String` can additionally require an implementation of
`DerefMut` for T. The line makes no prediction about that
different question.

A use through a shared base can extend its existing path.
Reading the pointer once and copying its address have the
same conflicts. No new restriction on the pointer slot can
be inferred from the extra edge. A formatting borrow of r
requires a shared read of r. It also precludes extending an
exclusive child across that point, even when the child had
already finished in the original program. Printing r leaves
no outstanding restriction from that print at the next break.

For blocks, an edit that extends a path needs all the
intervening ancestors, regardless of whether its spelling
was copied, moved or reborrowed. At each loan on a named
place, require no conflicting operation before the query
and no death of the ground owner. A private base has no
name, only one definition, a unique consuming reborrow and
a known death. There can be no independent access through
that temporary in the interval. Its storage death kills
only its own restriction. Therefore private links add **no**
further possible obstruction to an extended use of a named
receipt. Conversely, an obstruction at a surviving ancestor
precludes that extension by the very same outlives edges
as C. The earlier first-conflict calculation remains exact.

Separately, a new access must be compatible with restrictions
required by the original continuation. With r of type
`&mut i32`, consider the second argument of add.

| First argument | Place reserved | Restriction on `*r` | Read `*r` | Write `*r` |
|---|---|---|---|---|
| `r` | `*r` | reservation | yes | no |
| `{r}` | `*t` | active exclusive | no | no |

In the second row the first effect on `*r` is the **inner**
borrow. In the first row no earlier effect has made that
borrow exclusive. At the call the reservation
in each example activates. A conflict with an active reservation
can start at this later point. The argument does not let the
caller use a direct owner x in place of r. When r borrows
x mutably, the full path to x keeps that loan active in
both rows.

## D1 · Two derivations of the dates

On the typed side, take the exact place and the ordered
adjustments from HIR. A method's receiver and a written
`&*q` both identify a place. Classify the address by the
type of the base. The receiver's autoref is a separate
question from any dereference written inside it. Keep the
kind and possible phase of each actual adjustment. A
formatter gets the unadjusted path inside its checked
expansion. A block with an outgoing adjustment redirects
the destination to a private operand, emits its inner
history and closes, then appends the outer step. The cut
for that step is the number of events so far. Use the
temporary scope of the expression for each private base,
with the existing call rule for a reservation. This
construction is the induction of A in evaluation order.

On the instruction side, start from each actual assignment
to a reference place. A named source of a pointer transfer
must supply the particular reaching receipt at this instruction.
A private transfer must carry the operand already established
at its producer. Verify the mode of every use. For each
`Ref` compare the place, both types, the region of the base,
the edge of the reborrow and the transfer to the destination.
The common lexical index supplies the positions of the names,
written borrows and method receivers. A written dereference
in such a position cannot also account for a load. Require
each occurrence once and require a matching span in the
instruction. A shared-base `Ref` must have no issue at this
point. A mutable-base `Ref` must have the matching issue
even for a temporary.

At each named receipt require the same operand that the
concrete chain brings to this instruction. In a braced
mutable let the terminal instruction must borrow through
a private pointer. Its span can point to r **inside** the
block. Place the receipt just outside the outer brace.
Verify this order against all inner stores, drops, storage
ends, close cuts and the initializer inspection. At each
call require the particular operand at the indexed formal.
Reconstruct reservations from their issued indices, their
assigned temporaries and the activation map in both directions.
In the second row of the table it is the private issue that
activates. Matching one activation to one call without checking
the activated place would also accept the first row.

For the overlap proof, the source construction takes a cut
at the start of the reservation, even if the entire body
occupies one line. Apply the suffix calculation of C to
the active bindings at that cut and retain each witness on
the reserved place. On the MIR side, take the indices in
rustc's live set with the exact borrowed place of the
issuing instruction. Require a shared kind for each.
Recover their carriers by live intervals on the actual
local declarations and the reaching address chains. At
the activation require the reservation in the live set and
no other loan of that place. An ancestor on another place
can still be present. A reservation through a private
temporary has a fresh base and cannot have earlier readers
on it. Compare both the ordered receipts and their origins.

Recover each private base's storage end from the instruction
stream. Each reborrow has its own time of origin and can lose
its own restriction. Check C against the entire `Borrows` set
on both sides of every effect. Bound each editable break on
the correct side of each storage end. Reconstruct the possible
extensions separately from the actual operations on each
path. For formatting, the outer shared borrow and the inner
path must reach the same particular sink, with record order
and all region transfers checked as in 15. This accounts for
the additional inner mutable type without treating the
argument as a grant of mutable access. Equality is on the
resulting histories including private steps, gaps, witnesses,
versions and the first reason for each unavailable value.

## D2 · What the reader of the page can check

[Which answers come from the two readings?](19-answers.md)
lists the premises and the derivations required before the
first mark can be accepted.

Work backwards from the consumers. A method needs one receiver
operand at its resolved occurrence. Its incoming transfer
identifies the source and the method. A shared pointer copy
into len uses the ordinary copy arrow. A loan through a
mutable pointer needs the reborrow wording and the width
of the actual public loan. In particular, a reservation on
a temporary cannot authorize a line saying one can read
through a parent already lent exclusively.

The two outcomes of `let q = &*r;` differ in both the marks
and their explanation. With a shared r the copy arrow says
that q and r point to the same value. Require a shared
source and the same shared target. Follow q to its last use
when accounting for the earlier loan. With a mutable r,
the thin dashed arrow needs a distinct issue and hence
its own end. Neither arrow warrants a star. A star would
claim a read or store of T.

For a mutable initializer, compare the supplier's event with
the actual receipt. When the two are adjacent on one line,
with no intervening closing mark, a single arrow can give
both endpoints. Otherwise the earlier dot marks a move or
a loan. The later dot marks the receipt and cites the line
of its supplier. Require the same three links in both
directions, to the source, binding and outer close. Require
the actual closing cut, the intervening marks and the
final mutable reborrow at this cut. The move leaves its
slot empty. The loan changes the permissions of the
original place, even before the recipient's dot.

On the closing dot of a base, account for the restrictions
ending with its storage. A name that only **will** receive
the reference cannot yet be a named keeper. An already
evaluated operand can keep the original place borrowed
for a later call. The close then names and links that
call. Check its actual argument path and the continuing
restriction on the owner. The outgoing arrow avoids
dating a restriction on the closed slot to the later
return. No return arrow can end that restriction again.

Reconstruct the earlier loans from the checked dates of
issue and release. On the same receipt of the same place
take every issue preceding the reservation whose end has
yet to come. Check that each ends strictly before the
activation boundary. An entrance with the same event
count as activation still precedes it. For each receipt
installed before the reservation ask whether some use
is still reachable. Count both the final read on this
visit and the last dispatch at which a read on another
arm was possible. Require the obligations of the selected
receipts to cover exactly the earlier loans. On both the
dot and arrow require these names in binding order and
links to their declarations, the exact number of distinct
loans and their order relative to activation. No reader
means no such second sentence. Neither a later reader
nor a reservation on a different place qualifies.
The [sentence check](../src/steps/audit/contract/references/claims/basic.rs)
counts the covering intervals once per issue. The
[regression test](../src/steps/audit/tests/answers/sentences.rs)
changes two to one or three on both marks in add, including
the claims behind the words. Each change fails this check.

In [push_after_choice](111/push_after_choice.rs),
`c.push(if b { 1 } else { *p })` reserves c before b.
Link the reservation to the entrance on the first visit
and the read on the other. Combine the sites at the
common reservation. For `if b { *p } else { *q }` each
name has a read on just one visit. Both names count at
the reservation even if one is a copy of the other.
A copy leaves one earlier loan. Two independent borrows
leave two, each with its own end on each visit.

The fixed heading describes binding mutability and what
the `mut` in the type is for. The line at a break makes
the time-dependent claim. At a print, read the outer
borrow and the ends justified by the printed pointer's
ancestors, even for an occurrence inside a string.
Keep any overlapping reservations and their later
activations distinct.

### Whose address?

A column is too coarse a unit for a sentence. In the first two
functions of [borrowed place](19/borrowed_place.rs) the loan
that a new use of old would prolong is the same, on `*r`.
To see **why** the use fails, follow the link to the *later*
operation. In `pointer` the formatter takes the address of r.
That is a deep immutable access and conflicts with the earlier
loan, even though it does not take the address of `*r`. In
`string` the new loan itself is on `*r`. The linked issue gives
the losing path. The linked conflict gives the subject of
the sentence. In `waiting` it is the activation of add that
conflicts with a further use of q. The reserved operand
identifies the place. The completion row dates the loss
once the arguments are ready.

An end can require **two** subjects. In `stays` the formatter
releases r, but view still needs what r points to. The same
distinction matters on [line 25 of speak](19/speak.rs), where
the surviving issue is a reservation. Even with a fixed pointer,
the formatter can borrow r itself while push waits. A list of
uses limited to reading or borrowing `*r` would miss the next
statement in the very program being drawn.

For each end on a column
subtract **all** issues ending at that operation from those
issued so far there. An empty remainder warrants no further
claim, as in `together`. Otherwise the remaining issues give
the subject of “still borrowed”. Require the subjects to agree.
This test applies both on a separate end and on a direct arrow
that also states the end.

Why must they agree? Only on a mutable pointer column can a
public issue concern either the binding or its referent. The
only loans of the binding itself in this rule are formatter
arguments. Each lasts to the same completion. Between taking
those addresses and that completion the only public operations
are further such issues. None ends a loan, even if the
formatter must also keep an earlier reference alive. Thus at
a release or a break a remaining issue on that column can only
be on the referent. The drawing finds a surviving interval.
The reader instead charges the issues and their simultaneous
ends, checking the place of every remainder. In either form
the reader requires each subject in the actual sentence.

### Inside the argument list

In [show](19/last_pointer.rs) the address held by the formatter
is that of r itself. Extending the mutable loan of `*r` across
this deep read would conflict. A shared access to the fixed
pointer remains possible. The interval to the formatting dot is
therefore faded on `old`, while the double line on r stays full.
The cause on `old` names line 7, the underlined r. Line 9 is
the completion of the invocation. It still dates the end of
the borrow.
In `append` the last actual demand from `view` ends at `len`
but the reference can still be used before activation of `push`.
The extra grouping leaves both dates fixed. In `change` compare
an old shared reference with no subsequent demand. It too can
be used until activation.

### Which expression stopped the drawing?

A notice belongs to the first failure of the written rule.
The presence of the same word later does not suffice. In
[these examples](19/which_calls.rs) both `finish` and
`return_ticket` call a function named `drop`. The latter
calls a function in the lesson. Its argument transfer is
owed just like the one in `deliver`.

For the specific `drop` notice require a direct call, the
standard function and a final identifier spelling `drop`.
The first reader resolves the written path. The page reader
looks up the function type of the callee at the indicated
span and compares the definition with the compiler's
diagnostic item in `core`. It reads the last identifier
from the original file. Qualification and a raw prefix
preserve the name. A differently named import can lead to
the general notice.

For `vec!` with elements require a direct invocation of the
standard macro spelled `vec` and the **list arm**. The
distinction matters even in a compiling program. In
[repeat](15/which_vec.rs), `vec![s; 0]` takes s but yields
no elements. A semicolon separates the two expressions
of repetition at delimiter depth zero. A semicolon inside
a list element's block is deeper. On the pin, of the three
arms in `library/alloc/src/macros.rs` only the list calls
`box_assume_init_into_vec_unsafe`. The page reader requires
that call, the expansion identity of the standard macro,
the exact outer call site and the name before the bang.
Thus a matching name, a comment in empty brackets and a
repetition cannot justify the list notice. This observation
explains an exclusion. The only vector macro admitted for
drawing remains the [empty invocation](15-vectors.md).

Both claims apply to the resolved construct, whether or
not execution reaches it. They have the same grouping and
address rules as the other [notices](15-checks.md). Keep
the general notice when there is no more specific rule.

## E and F · Cover and inverse

Project the path to named operations, restrictions,
uses and breaks. A private receiver or intermediate
pointer has no column. The rule for its omission requires
its unique producer and consumer, preservation of the
target and a checked path all the way through. Any change
in permission must appear in the public loan and the type
delivered. No omitted step is a use of another named slot.
No intervening destruction, close, distinct demand or
change in an editable line is lost. A call's work and
private formatting operations have the rules of 12 and 15.
The transfer of a shared address pays for exactly one
copy, irrespective of the region edges used to establish
the address.

For the inverse, recover each source and destination
from its column or its indexed call and the linked tokens.
A transfer across a close has two separately dated facts.
A visible dot or intervening row forces that form. A
one-line arrow pays for both ends only in the adjacent
case above. A close names each waiting call with its
source occurrence. Repeated spellings are distinguished
by the linked sites. Apply the existing rule for a
simultaneous end or a return joined to its argument.
The overlap explanation is owed at the actual reservation
even if it shares a dot with an earlier loan. Its links
join the readers to that reservation before applying the
[excerpt rule](15-excerpts.md).
The page reader consumes the marks, links, widths,
line permissions and explanations for these facts in
order, and checks for missing and remaining marks. This
recovers a unique **public** account. It cannot tell,
and does not claim, which compiler-local number was
assigned to a private pointer.

### A bound before following the chains

The extra size condition of [17](17-reborrows.md) counts
local mutable reference bindings. Add one for each immediate
mutable reborrow from a private pointer into another private
pointer. Multiply this sum by the number of reference locals
in MIR, including parameters and temporaries, then by the
larger of the source height (including the extra [same-row positions](19-strokes.md)) and instruction count. The limit
is 1,200,000. Saturate on overflow. Check this using only the
declarations and loan table, before reconstructing any chains.

To see why the new term matters, nest blocks around r in the
first let of the table. There is still just one new name. Each
adjusted inner block can add another link. In general each
mutable link into a named local has its own declaration. A
mutable link from a name to a temporary either ends this
operand's path or leads on to one of those declarations.
Every intermediate mutable link between private pointers is
charged separately. A reservation goes to its call. A shared
link ends the mutable part. The grid bound already pays for
one start and end per carrier at each cut. The extra product
therefore bounds the remaining path scans up to a constant
factor. Each reservation adds at most one more cut per
issuing instruction and a scan of the carriers and loans
at that cut. There is one destination per issue. The same
bounds cover these scans. The restriction is per function.
