# What outlives the pointer?

Start with [mixed](68/on_leaving.rs).

```rust
let x;
let y;
{
    let p = &mut a;
    x = &*p;
    if c { y = &*p; } else { y = &b; }
}
let sum = *x + *y;
```

On the left two reborrows stop restricting `p` at the
brace. On the right only one does. Can we say that `a`
stays borrowed for `x` and **may** stay borrowed for `y`?

On the right, `y` points to `b`. But `y`'s lifetime must
include its use after the brace, and the assignment on the
left constrains that lifetime. The original loan of `a` is
still required for **both** names, even on the right.
See the [carrier lemma](68-receipts.md). The closing dot
says “a stays borrowed for x and y.” On the line just
below, the answer to the question about `a` has both
reasons too.

## Rule and statement

Keep the programs, compiler, visits, size bounds and
operational events of [68](68-picture.md). Consider a
local mutable reference `p` and the end of its storage
`t`. The parameter boundary at return has its own rule.
On each visit distinguish three questions.

1. Which restrictions on `*p` end with that storage?
2. Which loan of the underlying object is still required?
3. What is keeping each of these loans alive?

Only the first gives rise to payments. Where there is any
such payment, explain at this dot the object and its users
on **all** visits to the close. The object here is the one
to which `p` last pointed. An explanation on a column of
`a` about an independent loan of `a` has its own premises.

A and B stand as before. For C and D1 extend the shared
history at `t` by the following observation. D2 and E give
the statement above, the exact payment account and the
links for every user. F recovers these from the finished
page and the checked histories. This includes visits on
which no reborrow ends at `t`.

## C · Two ends

Write `Q` for the set of issues with a storage end at `t`.
For the last receipt of `p`, if any, trace the actual
suppliers back to the first public issue, if there is one.
Call it `i`. Include `i` if still present immediately before
`t`. On an incoming address there need be no such issue.
Let `L` be `Q` with this possible addition.

**One object.** Every issue in `Q` is a borrow of `*p` on
the last receipt. A replacement would have ended the
restriction earlier. A move leaves the receipt relevant to
the question about the old restriction. See [the rule for
replacements](68-receipts.md). Following the issue back
therefore encounters the same suppliers as following the
last receipt, with the additional first step through `p`.
The indices strictly decrease. If the last receipt came
directly from a parameter, following the address through
its moves identifies that parameter. Otherwise its earliest
public issue is either on an owned place or through such a
parameter. Thus nonempty `L` identifies exactly one object
on this visit. Several issues in `Q` can end at this one
position without any of them being an ancestor of another.

**Continuation.** The end at `t` is a consequence of the
restriction of a longer demand to the storage of its
base. A requirement ending earlier, even just before the
brace, cannot give such a payment. An original issue in
`L` concerns an earlier base. The primary effect of
`StorageDead(p)` cannot end that issue. A retirement is
neither a use by some other name nor a dispatch, and a
call cannot finish on it. Hence each demand present for an
issue of `L` at `t` extends beyond it. This argument allows
an earlier loss of storage of a different *intermediate*
pointer. The restriction on that pointer has already been
paid. No step reinstates it.

For each member of `L` collect every carrier whose interval
contains the cut before `t`. Use the uninterrupted demand
from the generation given by C of 68. Keep actual addresses,
dependencies through a lifetime, saved operands and input
lifetimes distinct. Count an installation only after it
takes place. A temporary in flight toward a later assignment
has no public name then. It can leave a list empty. An
operand in flight to a call already has a consumer, including
when it is forwarded through private reborrows.

[Inspect](68/closing.rs) illustrates the converse subtlety.
A plain `let` destination can be installed **inside** the
arm. Its initializer inspection after the join still needs
that receipt at the inner brace. Even with no further use of
the name, `a` stays borrowed for `x`. The words “because x
is still used” would suggest a later occurrence in the
program. Reserve those words for later value uses. A mere
mention or a need on a different continuation also warrants
only “for”. In the other arm, however, an adjustment
of the result leaves the installation **after** the close
of `q`. There, and in both arms of `inspect_mut`, the
operand is still private. The statement names the object
alone.

## D1 · Two readings of this observation

The [source walk](../src/steps/values/choices.rs) keeps the
latest installation while visiting events. It tests coverage
by the original intervals and the separately limited ends.
The [instruction walk](../src/steps/replay/loans/storage.rs)
uses the actual local at `StorageDead`, the first public
loan on the incoming MIR chain, the loans present before
that statement and the liveness and origins of every
carrier there. For a loan on `*p` it requires that very
instruction to remove it. Trace private copies by the
public operand that started the chain. The final local of a
saved operand can still lie ahead, so looking up the current
local as a final argument would lose a call. Under the
correspondence for carriers, installations, operand lists
and storage in [17](17-reborrows.md), [67](67-carriers.md)
and [68](68-receipts.md), the two selections give exactly
`L` and the same reasons for each issue.

Compare the complete maps, even when there is no closing
payment on any visit. This is a projection of the same
histories. It changes neither the loan sets nor the dates
at which the old observations were made.

## D2 and E · One verb per support

For a particular `p` let `D` be the visits to its close.
Write `V` for the ones with a payment and `W` for the ones
with an object selected by the preceding rule. For each
declaration or written call `u` let `N(u)` be the visits
where it accounts for **at least one** member of `L`.
Use one witness per incidence, including repeated issues
for a single user. Then

* `V ⊆ W ⊆ D` and `N(u) ⊆ W` for each `u`.
* At most one object is selected per member of `W`.
* Nothing requires `N(u) ⊆ V`. Nothing requires `W` to be
  the union of the `N(u)`.

An empty `V` owes no explanation. Otherwise the
[table](../src/steps/page/branch/table/storage.rs) has
three kinds of columns. The first retains each run of
payments. The second retains the object, the place of its
first issue and the sources of all the issues. The others
retain the users, each with its supporting issues and a
flag for an actual later use. The flag for a call means
a saved reference to that very object is needed in the
call. Take existential quantification over issues for one
user within a visit. Take universal quantification over
a set of visits before stating such a use on that set.

If `W = D` say that the object stays borrowed. Give the
alternative objects in declaration order as in
[68-sentences](68-sentences.md). When `W` is smaller
qualify the relationship to `p`. In
[either_way](68/closing.rs) the original borrow of `a`
**certainly** lasts across the close. On one visit `p`
was never initialized. “a may stay borrowed” would lose
a fact. The event which is possible is that `p` held a
reference to a value still borrowed at that point.

Conjoin users with identical `N`. The main statement
includes precisely those with `N = W`. A proper nonempty
subset gets a separate explanation referring to that
same value. See [upstream](68/closing.rs). The need for
`x` is certain. The role of `left` in keeping *the object
chosen by `p`* differs from that of `right`. Each alone
accounts for a continuing need of this object on one
arrival. The two arrivals are different. No joint need
of that object by `left` and `right` is asserted.
Neither explanation pays any further end.

Here are the sets for [vary](68/on_leaving.rs).

| Visit | Payments on `p` | Reason for the loan on `a` coming from `x` | Coming from `y` |
| --- | --- | --- | --- |
| 1 | 2 | Address | Address |
| 2 | 1 | Address | Lifetime |
| 3 | 1 | Lifetime | Address |
| 4 | 0 | Lifetime | Lifetime |

Thus `V` has three elements. Both user columns contain
all four visits. The one closing dot accounts for four
ends, all of them on the first three visits. The first
paragraph's result for `mixed` follows by keeping rows 1
and 2.

The links of the main statement include the objects and
the retiring sources on their contributing visits, or
the continuing issue itself on a visit without a payment.
Link each user's own token. Include the paying issues for
this user on this visit, or the original issue when none
of the paying ones accounts for the need. This rule also
gives the links of the additional explanations, restricted
to their own visits and users. For an incoming object keep
both the parameter and the place of the first issue, which
can differ after a move. Unions of sites are taken only
after computing those contributions.

The local account uses exactly the same rule restricted
to a single visit. A local payment there has `W = V = D`.
In the combined account every local payment occurs once,
at the very same position and with unchanged local order.
All the explanations occupy the dot for that position.
No changes are needed to the placement and clearance
argument of [68-picture](68-picture.md).

**Cost.** The restrictions on a given pointer die at
most once per visit. Each retirement adds at most one
further issue to inspect. Hence before collecting users
the number of entries is bounded by the sum of the counts
of loans and local pointers. On one entry each carrier
can give at most one reason at that point. Charge each
reason to its issue or extra retirement and the named or
private carrier. The [existing](68-table.md) bounds on
rows, occurrences and carrier cells therefore apply.
There is no product over the possible subsets of users.
One class needs at least one user with that actual set of
arrivals.

## F · Read the reasons as well as the bill

The [page reader](../src/steps/audit/contract/basis/permissions.rs)
recovers the last installation from the changes of state,
the first issue from the chain in supplier order, and all
the surviving demands from the connected components of its
own interval cover. A local loan on `*p` present here must
end here by C. Check the whole observation in the submitted
histories. Require for every user an obligation reaching
strictly beyond the close, for a named receipt its actual
installation and a subsequent demand for it, and for a saved
operand its call in the future. To count an inspection alone,
require that exact inspection of the same slot and receipt
after the close. Trace the link of an incoming object through
the reader's independent table of write targets.

For each local [contract](../src/steps/audit/contract/loans/storage.rs)
retain the resulting account even in the absence of a payment.
Collect the participating contracts afresh by user, in
[lists of visit indices](../src/steps/audit/marks/branch/family/storage.rs).
Test equality of lists and recover every required conjunction
and its witnesses. The first list consists of precisely the
visits with an object. Check even an empty set of names
for that list. Read the predicates from the hover. Read the
identifier, order, repeated links, contributing visits and
costs from the mark. Require the same claims and underlines
on both projections.

On a straight visit read the index and length of the run in
`shared.ends`. On a family read a constant length per visit
only if all visits pay and their lengths agree. Otherwise
require the total together with `V`, and also `W` when the
two sets differ. For each additional reason recover its
proper subset of `W`. None can repeat, substitute for a
payment or cover a visit outside `W`. The
[separate count](../src/steps/audit/marks/branch/destruction.rs)
uses the lengths of the individual contract runs. Restrict
again by visit. Every issue observed paid has exactly one
place in the local run. Every user observed present has
exactly one relevant clause. Conversely every such issue
and user is recovered. An arrival with only a lifetime
requirement and no payment is essential to this conclusion.
An anonymous private transfer is recovered from the
operation and the corresponding sites, without inventing a
name for it.

## Where else could a list lose a qualifier?

Here is the invariant for this vocabulary. The operands
of a conjunction have the **same** domain for the stated
predicate. A common mark, name, date or witness alone
implies no such equality.

* Lists of keepers can vary independently. The three
  sites are the [break](68-words.md), the
  [reservation](68-sentences.md) and the close above.
  Each takes terms with individual incidences. Only
  [one operation](../src/steps/page/branch/table/incidence.rs)
  groups them in the writer. It partitions by mode and
  exact nonempty support. Restriction to one row precedes
  grouping when making a local account. Thus it cannot
  promote a possible reader to certain or turn a certain
  reader into a possible one by including another name.
* At the end of a borrow a **last use** list identifies
  a particular charge. The whole ordered tuple of names
  belongs to [its key](../src/steps/page/branch/table/payments.rs).
  A different tuple cannot be added to the same charge.
  Each name is required on all its contributing visits.
  A return arrow can have fewer visits than the receiving
  dot. Check the tuple even on visits without that arrow.
* A plural subject in [an objection](68-sentences.md)
  names actions all known to have happened, with equal
  predicates and date. The action which first cost a
  receipt its use has a separate incidence. The qualifier
  on a [stroke](90-joined.md) concerns the visits sustaining
  that stroke. A stroke carrying an edit inherits the
  complete account of that edit.
* A list of possible addresses is a **disjunction**.
  Take the projection of the single target supplied by
  each contributing visit. The disjunction for the
  closing dot has the same proof by the one-object lemma.
  No inference of simultaneous possession is valid. Lists
  of dates are projections of the stated occurrences,
  with the maximum taken per visit for last demands.
  Notices list complete definitions from the inventory
  and make no claim about arrivals.

These are assertions about the present forms of sentences.
Adding a new joint predicate requires identifying its
domain, proving the common parts on that domain, and
checking the same incidence in the independent reader.
The [projection](../src/steps/page/branch/table/tests/projection.rs)
and [alteration tests](../src/steps/audit/tests/paths.rs)
exercise this obligation even where the same English text
could refer to different sets of visits.
