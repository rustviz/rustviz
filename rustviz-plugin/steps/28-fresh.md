# Two fresh addresses

[Either](28/either_owner.rs) needs one name on the far side of
the join. Can we take a short immutable borrow of `a` just before
`show(r)`? Yes. A mutable one? No. Can we tell whether `r` points
to `a`? No. Both loans are in rustc’s set at the call.
**Each visit to the call has exactly one of them.** Here is why
these answers fit together, and why simply drawing each visit to a
join in isolation would be unsound.

The [general rule](67-carriers.md) now covers this case. The
specialized checks described here are in `written/branches/fresh.rs`
and `lowered/paired.rs` at `980af6043`.

## Rule

Keep [27](27-suppliers.md). Add the following family, subject to
the same general limits and the existing rules on syntax, item
types, side effects, names and calls. Lower-case letters stand
for distinct bindings. The three parameters may be mutable. The
local `r` is fixed and its type may be annotated.

```rust
fn f(c: bool, a: String, b: String) {
    let r;
    if c { r = &a; } else { r = &b; }
    show(r);
}
```

* The test reads `c`. Use `if`, a boolean `if let` with `else`,
  or an exhaustive two-arm boolean `match` as in 22 and 24.
* In either arm choose either `String`. Supply its shared address
  directly. Alternatively write the choice as the initializer of
  `let r`, with the address itself as each arm’s result.
* A block arm can also send the **other** `String` to a unary
  by-value function returning unit. This may come before the
  address or after a completed assignment. A single operation
  needs no block where Rust permits. Keep the unit tail variants
  of these forms, including at the common unary call taking
  `&String` and returning unit. No explicit return.

The source rule sees
the two definitions together. In the result form there is a
single written let with two suppliers. Counting assignments to
`r` would give the wrong test. There is no borrowing expression
before dispatch and no assignment after the join. In particular
[earlier](28/fresh_only.rs) is outside.

Use the same compiler, profile, normal completion, edit and display
premises as 21–27. The claims below concern the Rust 2024 lowering
on that compiler. A change to the lowering lemma below would require
checking membership and the argument again.

## A · Receipts and suppliers

Write `i` for the arm number, `Lᵢ` for the loan taken on that arm,
`oᵢ` for its owner, `Rᵢ` for the installation and `U` for the operand
of the final call. Occurrences distinguish `L₀` and `L₁` even
when the two owners are the same name and even on one line.

The two ordinary words are the two arms in written order. This
follows from 21, 22 and 24, including the accounting for candidates
with imaginary edges. Up to the dispatch all three inputs are
installed. In the assignment form `r` has entered scope empty.
On word `i` the only possible move is of the other input. The
issue reads the original receipt of `oᵢ`. The installation uses
this issue once. Neither the move nor its call can change the
owner, the holder or the other arm. For a result the destination
passes down through the arm as in 23 and the inspection at the let
sees `Rᵢ`. The name becomes visible at the let boundary. For an
assignment the already visible `r` changes state inside the arm.
In either form `U` copies `Rᵢ`. At ordinary exit only the inputs
that have not moved can owe destruction. Apply 21’s correspondence
with the elaborated drops, including any one drop reached from
both arms.

**Lowering lemma.** Follow a shared address in analysis MIR.
A direct `Ref` of the owner either installs the result or feeds
a private temporary. A transfer to a typed destination can insert
a shared reborrow through the previous temporary. In particular,
the two arms need not have the same transfers. An annotation
can require a reborrow on both arms. It can also require a
**common** reborrow. In [annotated](28/at_match.rs) each
arm writes a temporary and the common code reborrows that
temporary into `r`. In an assignment, moving
the completed scratch value to `r` is also possible. The final
argument is a shared reborrow through `r` in the same call block
on both words. These cases follow from lowering to a place,
assignment via a temporary and the shared coercion of an input.
The shared reborrows through a shared pointer add no index to
`BorrowSet` on the pin. None changes the owner receipt.

The instruction test starts
with the reference local which has two definitions. Call it `J`.
On each ordinary walk it requires one chain of reference destinations. The first source
is a named `String`. Each subsequent source is the immediately
preceding pointer, with only those transfers permitted. There is
one installation, then the shared reborrow used as the sole moved
operand of the common call. Check all reference definition
blocks up to and including the write to `J` are absent on
the other word. From there the suffixes are identical, even
in instruction locations. In particular check the issue selected
by each walk against its own arm. The ordinary operand, scope,
call and temporary accounting also runs. Thus neither an old
supplier passed through an arm nor a common issue in the prefix
can serve as a fresh issue. Replay pairs its own receipts with the
source history only after its walk.

When `J` is the temporary before `r`, the common reborrow
takes the particular value just delivered to `J`. On the
address-to-installation segment there are only forwarding,
storage and control instructions. A move of the *other* input
in a result arm must come before its address. No other operation
or editable point of that arm intervenes. Thus the public
delivery to `r` can still be placed at the arm result, before
the common inspection, with the full segment checked for
reaching value and demand. The first editable point after
the let follows the actual common installation.

The reader keeps [the physical join and the delivery](../src/steps/replay/control.rs)
separate. It permits extending the arm’s public event list by
one only after verifying the actual instructions from that join
through the installation as a continuous chain of shared
reborrows. No other public event can intervene. It dates the
write at its actual instruction for initialization, demand and
edits. In particular the last break **inside** an assignment
arm can have the same event count as the next common break.
The former can have one arrival and the latter two. Identify
them by their enclosures, never by that count.

## C · Two projections of the same graph

Consider two different questions about any carrier.

1. Which reference value reaches this use on this word? Following
   the actual reaching definitions gives `Lᵢ` alone, all the way to
   the operand. This is a question about **contents**.
2. Which issuing regions have paths to the carrier’s region?
   Follow the directed outlives constraints on the whole body.
   For each arm-private temporary the answer is its own issue.
   From `J` through `r` to the operand the answer is both. This is a
   question about **constraints**.

To see the second assertion, contract mutually outliving regions.
A fresh shared borrow flows forward to each of its transfers by
subtyping or reborrowing. The reference is covariant in its region,
the pointee has no lifetime, and there is no input lifetime,
invariant projection, return constraint or second use to add a
back edge from a common destination to a private carrier. Both
definitions supply `J`, whose region in turn reaches every
remaining carrier through the last operand. The input at the
call takes this one shared pointer. It adds no edge back to a different supplier. These are
all the reference destinations. The [relations reader](../src/steps/replay/loans/relations.rs)
computes all issuing ancestors on the actual component graph.
It requires exactly two borrow indices, neither reaching a
universal region. It checks the two sets above separately for
**every** carrier, including the one on an arm with an extra
reborrow. The proof retains the two sets at the common locals, including the extra temporary in
`annotated`.

For bit `Lᵢ`, entry is clear. On a word the only generator is
its own reservation. There is no way through both generators,
even taking the imaginary edges, which leave empty candidates
before either issue. Thus no bit is set on the way into an arm.
After generation, the use of `r` requires its value back to that
installation, and the private transfers require their inputs back
to the issue. A move of the other owner cannot kill it. Demand
passes through `U` and the formal to the call as in 25–27. No
later use of either reference or reference-valued drop can carry
it further. The end on each word is therefore after the call, one
bit per visit. A statement **added** below the call can of course
use `r` again.

Fix the inferred regions on the full graph. Primary generation
and early and primary kills distribute over union. Thus taking
the union of the incoming projections at every location gives
rustc’s result, including both bits in the common interval. Empty
imaginary detours before generation do not change this calculation.
There is no return edge from cleanup. Replay checks the transfers,
their union against the cursor, the first and last uses and both
reasons at the call. As in 27 a global set alone could not certify
either the end or its attribution on the individual visits.

## B · Why one edit still factors

An edit is the single inserted operation of 16, rechecked with
the rest of the crate, including all arms. The possibility of
a **new** flow through a carrier invalidates a general argument
from independent arms. Suppose an address is taken before the
test. One arm forwards it to a common pointer. The other changes
the addressed value and supplies a different address. Demand at
the common pointer can propagate through the first assignment to
the earlier loan. That loan can also be generated on the second
word and can meet the change there. See [the bridge](26/supply_limits.rs).
An intersection of verdicts on separately compiled arms misses
this mechanism.

Here every carrier having two origins is strictly downstream
of the two exclusive generators. For a new requirement on `r`,
even if it propagates through the common region to both loans,
a conflict still needs **generation** of that particular bit on
a prefix reaching the conflicting point. Before dispatch neither
bit exists. On a leg the other bit is absent. On the common suffix
every reaching definition is an ordinary arrival. A new use only
on one leg cannot cause a change on the other via an old owner
address. Neither owner is touched on its own issuing leg between
the issue and the already obligatory common call. Even for an
extension below the call there is no operation on either owner
between the call and the proposed use. A move on the opposite
leg is of the owner whose loan is **absent** on that leg.

In detail, take the actual frontier of [21](21-if.md). The
candidate and suffix arguments of 27 apply before dispatch and
inside the arms. In the initializer the result is carried across
the tail to the boundary of the let, with no statement break
between forming the address and installing it. In the assignment
form a break follows the installation only after the assignment
is complete. Redirection of a unit tail adds no intervening
reference. At a shared break take all its arrivals.

* A read of an owner needs it present everywhere. A short
  exclusive borrow also needs a mutable binding and absence of
  its loan on every arrival. Assignment needs a mutable binding
  and that same freedom. A previous move is immaterial for that
  assignment. A take requires presence, no conflicting loan and
  no subsequent use before replacement. A later issue counts as
  a use. Apply these tests also on the prefixes before any issue.
  Each local restriction supplies an actual conflicting word.
* A use or copy of `r` needs its installation. On a completed arm
  it has the address of a still present owner. At the join this
  remains true even if **neither** owner is definitely present.
  The generation argument proves the use can extend each selected
  issue safely. A borrow of the binding itself does not write
  through the pointer. Its exclusive form needs `mut`. Installing
  an independent value in `r` would encounter either an earlier
  installation or a later installation on the same word. In the
  result form there is no editable break with an empty visible
  `r`. Thus no admitted insertion creates a third supplier.

Conversely the short ground operations introduce no flow to
a carrier. An independent replacement of a ground value cannot
extend a loan, and the only possible later read of that value
is checked against presence. The cleanup and initialization
arguments of 21 and 25 apply, since no carrier has a destructor
or can be read on cleanup. This exhausts the edits. In particular,
before the call of [other](28/other_owner.rs), a read can fail
from a move on one arrival **and** assignment fail from a loan
on the other. Checking one preferred cause in place of both
questions would be wrong.

On the source side intersect the verdicts on every break. In
[replay](../src/steps/replay/control.rs) require exactly the
demand from `Rᵢ` through `U` on word `i`, including the holder,
the issue, and the selected owner. Apply the ordinary check on
each gap’s entire set of arrivals, its incoming states and the
actual compiler frontier. Accumulate the verified demands across
these arrivals before testing the edit. Only this two-definition
case replaces equality of the named demands by union.

## D1 and E · What to show at the join

Keep distinct the facts “is borrowed on this visit”, “is
initialized on every visit” and “a proposed edit works”.
The holder is always readable once installed. At a shared break
*after* installation its referent is the common owner if these
agree, otherwise one of the two listed owners. Link both issue
sites even when these name the same owner. The claim about its
contents survives the end of the live interval.

For each owner let `D` be the visits, `H` the ones on which
`r` keeps its borrow alive and `M` the ones lacking a value.
Then `H ∩ M = ∅`. All these sets are exact by A and C. Until
the return, `H` is the inverse image of the owner under
`i ↦ oᵢ`. Below it `H` is empty. The following cases exhaust the arrivals.

| Arrivals | Meaning on the page |
| --- | --- |
| `H = D` | The owner is borrowed by `r`. Link both issues on a common interval. |
| `∅ ⊊ H ⊊ D` and `M = ∅` | It may be borrowed by `r`. A short shared borrow works. A mutable borrow fails. |
| `H ≠ ∅` and `M ≠ ∅` | It may have moved. It is borrowed on the other arrival. Even a mutable binding does not allow a replacement here. |
| `H = ∅` | Use the earlier rules for a full, partly moved or moved value. |

The first three rows follow by enumerating the **two supports**,
not by naming a run-time condition. They account for every
possible nonempty demand in this family. In the mixed row retain
both the move site and the loan’s support. On a fixed binding
there is no need to attribute inability to mutate solely to the
loan. The vertical access at a join is the lesser permission,
with missing below shared and shared below free. In particular
joining shared with free never gives missing.

The common read and the return of its one call are definite.
There is one end on each incoming word with a different issuer.
Represent the two ends by one dashed stem and two tips, even for
[the same owner](28/same_address.rs). The stem says **one** and
links the call, operand and both issuing places. Each tip says
“on this way”, links its own issue and the common use, and has
the support of the corresponding arm. Its owner dot has the
same support. The first arm pays the upper tip. The glyph and
ring are common. Selecting a leg therefore leaves just that
leg’s end emphasized. Only one payment appears on either projection.
The gap on the far side retains any missing arrivals. If both
tips have the same owner keep the restrictive stroke between
the dots. There is no insertion break inside this sign.

## D2 and F · Recovering the alternatives

[The page reader](../src/steps/audit/marks/branch/family/fresh.rs)
looks for different issuing sites held by one reference in
the compiler histories. On these members it must find exactly
one such name. It requires a direct issue and installation on
each leg, and collects the unique end on that leg. It checks
the same operand, call site and row, both supports and the issue
order **before** accepting an account at the join. At a break
it checks each incoming reason against that leg’s owner, the
two installation states for `r`, and the partition by borrow and
loss for an owner. It derives the common sentence and the exact
sites from that partition. Thus an unused second origin, a
certain loan in place of a possible one or loss of the evidence
for a move changes the account even when the refusal stays the
same.

For the return the reader consumes one common stem, dated at
the call, with both keys. It recovers its ring from the circle,
then asks for the two keys at the indicated tracks and on their
own supports only. In each [projection](../src/steps/audit/tracks.rs)
there must be a complete route from that ring to the owner dot,
and the usual copy and call accounting must balance. In the other
projection only a continuation is owed at this tip’s height.
The [stroke check](../src/steps/audit/marks/branch/lane.rs)
takes the meet on common segments between these stops. Matching
the full captions and source lists and exhausting keys on both
visits then recovers all the occasions, even when the endpoints’
names coincide.

For realizability, the rightmost receiving column forks for an
address. It contributes a half-spread of at least 33 pixels to
the ordinary column separation. The next centre is at least
137 pixels away. Put the ring 76 pixels to the right of that
receiving centre. A 30 pixel stem reaches the left edge of
the call sign centred another 40 pixels to the right of the
ring. This fits even next to a column that did not fork. Use
three otherwise vacant successive tracks 36 pixels apart. The
tips leave the ring at offsets `(−5, ±5)` and bend at
`(−36, ±36)`. Even the nearer horizontal run reaches from
40 pixels off the owner to 6 pixels off it. It has room for
the head and visible dashes. The two shoulders separate before
either invisible hit strip starts. The horizontal stem and its
hit strip extend to the right only. The ring, drawn above the
shoulders, has its own common meaning. Elsewhere keep the track
separation and foreground crossing conventions of 21–27.
These checks concern the specified SVG and interaction model.
Whether a student immediately reads two tips as alternatives
is a question for readers.
