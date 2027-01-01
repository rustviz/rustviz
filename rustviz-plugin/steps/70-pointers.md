# A mutable pointer across a decision

In [outside](70/base_ends.rs) the borrow on line 10 has two
possible ends. The name `p` goes out of scope **before either
of them**. At the beginning of line 13 we can write `*q = 2;`.
Even reading `n` there would be an error.

## Rule

Apply the pointer rules of [19](19-pointers.md) to each straight
part of [59](59-names.md). In particular allow a local mutable
reference, a later first assignment, a reference through a
block, a reborrow, a load and an indirect store. This includes
a scalar copy through a pointer as a condition or as a subject
for literal patterns. Keep the shared compiler, edition, limits,
normal continuations and insertion questions of [36](36-with-19.md).
The four exclusions there for these operations beside a choice
are retired. The earlier position rules still keep an unfinished
reference operand from spanning a decision.

For this step each named pointer has at most one written
installation and a decision cannot supply a reference result.
Keep [28](28-fresh.md) separately until the general rule for
more than one supplier. An installation can occur on just one
arm. A use of the value already requires a reaching installation
on every arrival. Require that also for a lone `match p { _ => … }`,
where rustc need not require a value. This last proviso concerns
**installation**, and a later move is possible.
The [written check](../src/steps/written/branches.rs) saves
the list of dominating installations before reading an arm
and restores its old length on leaving it. A fresh installation
on that arm cannot dominate a later common point. A single
wildcard has no alternative and needs no restoration.

The proviso has a purpose. Consider the following function.

```rust
fn example(c: bool, mut n: i32) {
    let p = &mut n;
    let q;
    if c {
        q = &*p;
    } else {
        // Can n be assigned here?
    }
    match q { _ => () }
}
```

The answer is no. The lifetime for `q` can require the original
loan of `n` on the second way, through the constraint made on
the first. There is no loan of `*p` on the second way. Writing
through `p` there works. A proof that counts just the loans
supplying an actual receipt of `q` would miss the objection to
assigning `n`. This example will require the same treatment as
a join with several suppliers.

## A · One event or several?

Use event indices within a visit and written occurrences across
visits. In [turn](70/projected_test.rs) the instruction for the
inner test copies `*p`. The preceding place mention requires the
same pointer and takes no value. There is one written use, and
only the copy contributes an operand. Compare the ordinary `if`
in `decide`. There rustc has copied through the pointer into a
temporary **before** the switch. The leading Boolean negation
interchanges the successors as in [44](44-not.md).

Use the same distinction for the other compound operations.

* A compound update has a read and a store, even if issued by
  one instruction. Date any intervening checked arithmetic as
  in [18](18-dereference.md). The pointer remains installed.
* A replacement of an object requiring destruction takes the
  incoming value, drops the old one and installs the new one.
  Its successful installation and the twin on cleanup use one
  target occurrence. Only the former changes contents on a
  normal visit. In [replace](70/targets.rs) the subsequent
  move observes either the new contents or the parameter.
* A call uses its own saved operands. Reading a local to supply
  one can be its last read, even when it keeps an earlier
  object borrowed until the call returns. Apply the version
  rule of 19 separately on the two visits to
  [together](70/more_pointers.rs). A call with a mutable
  argument permits a change. It does not prove one.

These cases extend the dispatch and consumption inductions
of [43](43-contract.md). Follow the actual selected successors,
empty candidates and returns. A pointer receipt, if any,
identifies the same installation wherever it is reached.
Every reborrow follows an earlier receipt and each intervening
private transfer has the type and single consumer required by
19. Whole-value assignments and drops still affect just their
selected place. Conversely every new effect on that place
comes from one of the operations above or an ordinary operation
of 19. Thus a later read has both the receipt of its pointer
and the current version of the object reached on that visit.
No knowledge of the run-time selector is used.

## C · Two dates for an issue

At a prefix ending with a dispatch, take **all continuations**
of that prefix. A carrier crosses the dispatch if some
continuation uses the receipt after the dispatch. A use of the
pointer by the switch itself is insufficient. For each issue
on a visit collect the following requirements.

1. Take the uses and deliveries of 19 on that visit. Include
   inspections, reached mentions of the lifetime and obligations
   of saved operands and packages.
2. At every dispatch still requiring some carrier of this
   issue, take the entrance selected on this visit. Retain
   the carriers and all their uses still possible just before
   selection. Include inherited issues along each reborrow.

Let `U` be the latest of these requirements. At an entrance
with no further demand on this visit the uses in the second
clause are all elsewhere. An entrance precedes its first
operation, even on an empty leg. Use the order of the tests
for successive such entrances without an intervening operation.
The end of the restriction is the earlier of `U` and retirement
of its **own** base. Retain `U` even in the latter case.

**Claim.** Until that end each demand has a witness in a
carrier, and every surviving issue has such a demand. For
the first direction walk back from the requirement. On a
straight part apply 19. Crossing a decision backwards, a saved
operand cannot be in flight. The carrier must have an incoming
installation. A copy or reborrow made later uses that carrier
first. The only rule allowing a lifetime demand without a
value use is the mention, and its installation dominates by
hypothesis. Even a moved reference has a unique former receipt.
Thus no earlier requirement can have a different issuing
ancestor on the other arm. A continuing need propagates
through any number of these crossings. The original issue
has been generated on the prefix in question. Killing one
intermediate restriction at storage death leaves all the
other issues in the chain subject to their own dates.

Conversely trace the region inclusions from a surviving
issue to a use, inspection or private obligation as in 19.
Every named carrier on this path has just one supplier.
Before its definition a use can require the supplying
carrier through the defining operation. A lifetime mention
cannot bypass that definition. No choice of arm can add a
second constraint into a common receiving slot. A branch
away from the current visit can therefore contribute only
while a continuation still has a use of an incoming name.
Take its last such dispatch. Imaginary transfers between
empty candidates can postpone the actual loss until the
candidate's real successor, with no intervening observation.
This gives exactly the second clause. An issue with a dead
base has no surviving restriction there. The proof covers
private bases and the earlier read inside a reservation by
the separate transfer and phase lemmas of 19.

For `outside` the restriction on `*p` ceases at 12. The
requirement for the object is on 14 or at the entrance to the
way past the `if` on 13. The restriction on `n` reaches this
requirement on either way. The date of a **name's** last use
is a third question. A pointer and its copy need not cross
the same decisions just because the issue is still active.

## B · The added statement

Fix a written break. Keep exactly the active declarations and
winner of [59](59-names.md). For an added use the needed
lifetime can extend backwards to the installation, then
through the same, unique, supplier chain. On each visit
there is no gap from the installation to this added use.
An ordinary move of the pointer itself can defeat its use.
A move, mutation or conflicting access on any surviving
base can defeat the extension. Use the first obstruction
of 19 for each receipt. In particular, moving a pointer
does not make a reborrowed value outlive a conflicting
earlier operation.

Independently a proposed take cannot leave a subsequent
value use before a new assignment. Scan to the first such
use or new definition, ignoring bare place mentions for this
question. In [after_move](70/mentioned_pointer.rs) `p` has
moved on 13. Its mention on 15 still requires the lifetime.
Reading `n` before the decision fails. Writing through `q`
works. No use of the former value of `p` is implied.

A proposed assignment to the pointer itself is shallow.
A restriction on the referent can prohibit moving the pointer
while leaving replacement of the binding possible. Use all
the individual permissions of 19, including the exception
for offering a replacement for an incoming mutable reference.
Intersect them over visits to **this** break. Each failure
has a witness on a visit, with a later use possibly supplied
by another continuation of the prefix. Conversely any
conflict introduced by the new statement has either an
affected surviving issue on some arrival or a new use of
the same unique chain reaching a prior obstruction on some
arrival. No addition in this vocabulary can give an old loan
a further named supplier. These cases and lookup, initialization
and later uses exhaust the tests. Numeric and contents
changes are opaque throughout.

## D1 · Charging the other arm

The [instruction account](../src/steps/replay/loans.rs)
recovers every carrier's actual live interval using the
whole graph of MIR definitions, uses and successors.
It separately checks liveness without bare place mentions.
Check the complete borrow set on both sides of every
instruction, including private issues. If a transition is
at the switch, look among the **successors** for a need
for the incoming pointer. With none, require a last use
in the actual instruction. With one, identify the uses
reachable through live points until definitions. Require
absence of a continuing demand on entry to the arm.

An instruction span can include both pointers in `*p = *q`.
It is insufficient to use the span of an instruction on the
other arm as the pointing link. Record the pair of location
and compiler local. [Resolve it](../src/steps/replay/loans/departures.rs)
on a walk visiting the actual use, with the full operand
account. Keep all uses in a computation, even several of
one local. A paired mention and switch, and the two stores
after a replacing drop, have already had their places and
correspondence checked. Attribute each pair to the same
written token. Collect the distinct tokens in written order.
Require identical accounts on repeated visits to one
instruction. This checks an absence just as strictly as
a last use on the selected visit.

## D2, E and F · Reading the page

The [third reader](../src/steps/audit/contract/basis/family.rs)
takes the latest dispatch for **each receipt** by scanning
the common prefixes and the uses beyond them. It recovers
the issuing paths from the operands and propagates those
dates independently. Compare the dates of the object,
each surviving restriction and each individual keeper.
The [state reader](../src/steps/audit/contract/conclusion.rs)
checks absence, moves and the first obstructions together.
A reference can lack a receipt on some visits and have an
obstructed one on others. Group only causes on the same
place and with the same verb. Include each group's dates
and use the possible form precisely when the group misses
a visit. A moved holder still needed for its lifetime
requires the lifetime wording. Read the permission on
the common interval from the agreement of all the premises.

For the starred dot require a read or a write through that
pointer and the right referent. A saved copy and its receipt
need different keys even if both claims cite the same token.
Charge the latter at the target, likewise the independent
store in a compound update. A drop through a pointer
requires the old value's destruction on every visit to the
dot. Check its order and claim at that dot. The missing
arm in `replace` never visits the dot. A storage death can
also discharge several loans. Charge that run at the
closing slot, in addition to the name's close. Give the
close its own track.

Apply the stop and slant arguments of [38](38-ink.md) to
these additional marks, including the loss of permission
when the first incompatible access is through a pointer.
An entrance arrow inherits the access kind of the issue.
In particular the mutable return's shaft has the width
of a mutable transfer. The release in `choose` precedes
the fork and the test has a star. In `turn` the other
entrances are separately payable. At no intermediate
height inside a compound transfer is there a new source
break. The existing separation, track and whole-page
bounds apply to these tracks as well. The checks concern
the specified marks, links, dates and questions. They do
not establish how quickly a student can follow a nested
chain of reborrows.
