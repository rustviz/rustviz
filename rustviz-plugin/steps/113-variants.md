# 113 · The name below a variant

In [label](113/envelopes.rs), `mail` supplies a copy, a
String and an address. The address keeps `mail` from being
overwritten until `push` returns. The String that moved
still belongs to `name`. The String that was borrowed can
owe a drop when `mail` gets a new value. There are three
different questions here.

## Rule

Extend [111](111-arms.md) for enums of the closed types,
including `Option` and [Result](112-result.md). A candidate
can test a variant and select its numbered or named fields.
Below that test use the product patterns of [110](110-bindings.md)
with no further test. Omission by `..` and a wildcard are
allowed, even without a binding. A sole variant can also
supply an irrefutable pattern. Keep the earlier tests of
usefulness and exhaustion. Use the actual constructor and
field definitions, including through aliases. A new selection
comes from a named place. Retain the earlier restrictions on
expressions, reference depth, products and storage of addresses.

Use Rust 2024 at the same pin, with the earlier hypotheses on
typing, lowering, normal completion and page delivery. In particular
the observed drops are the retained MIR operations on normal
successors. A retained whole Drop can call glue which itself does
nothing for the particular variant. The list here ends at that
instruction.

## A · The field and the case

Number an enum projection by a variant index followed by a
nonempty field path in its product. The node with just the
variant index is a downcast. It supplies no value on its own.
Count it in the expansion bound, with the names of all of its
fields, including those hidden by a rest. Stop at another
opaque sum. The first actual selection requires the expansion
for the whole binding. Earlier whole operations do not have
component numbers to change.

Erase the irrefutable parts to get precisely the earlier tag
test. On each of its edges take the frame of 111 and apply the
installation rule of 110 to the corresponding product. A
projection extends the place *of the subject*. Evaluating a
discriminant does not fetch any of those fields. An enclosing
`@` is still installed after the names inside it. On an
irrefutable entrance use the unique variant with no test.
This covers every new supply exactly once, by induction on
the patterns. In particular there is no transfer for the
wildcard in [some](29/with_a_field.rs).

Track the receipt of the whole and the portions still present.
On a partial move restrict the **balance** to the selected
case. Keep the unmoved portions in declaration order, using
the same subsumption as [100](100-fields.md) inside that
product. No second variant can contribute. A move from an
unopened sibling would have to enter a different arm or
read the discriminant of a partially moved value. The former
requires another selection and the latter fails rustc's
initialization check. A new whole installation starts again.
The checking bits for a source edit and the flags of drop
elaboration are separate from this balance.

### Which instructions survive?

An enum cannot be charged for every field in its balance by
the product rule. Consider [one, both and extra](113/tariff.rs).
In `one` a private test of the old tag can choose between a
remaining field and a single whole Drop shared by the other
variants. In `both` the compiler keeps the test but neither
a field Drop nor a whole one. In `extra` the way that skips
the match reaches that same kind of test without knowing the
tag. Some of its answers have payments, some have none.

Here is the specialization of the pin's `elaborate_drops`
and `elaborate_drop` passes. Take one candidate site (an
installation replacing a value or the end of its storage).
Collect the incoming words **before** deciding what to
charge on any one of them.

* For a subject needing glue, take the move paths of the
  pin's drop pass. Besides the root they are the downcasts
  on field moves and the ordinary prefixes of the moved
  paths needing glue. The pass stops at a field with no
  glue. Only whole installations can replenish these paths
  in this grammar.
* At each tracked place keep two possibilities, initialized
  and absent. Installation sets the former alone. A move
  sets the latter alone in its subtree. A discriminant edge
  sets the latter alone in the excluded variants. A possible
  mutation can supply initialization without proving presence.
  Take the union of **each** bit at the site. The root can
  be absent on another arrival. This is the ordinary forward
  analysis on the acyclic graph, since the transfer functions
  distribute over nonempty unions.
* For a deep query take the disjunction over a tracked
  subtree, including its root. No possible initialization
  gives no Drop. No possible absence gives a complete Drop.
  With both bits, a singleton is conditional and a larger
  subtree opens. A conditional tests the actual flag on this
  prefix. Whole installation sets the flags, a move clears
  those of its subtree. An exclusion at a written switch
  changes the dataflow bits without writing these flags.
* For an open enum, guard the tag access by the shallow
  root obligation. For a tracked downcast enter its ordered
  field ladder. All other variants use a single fallback.
  It is a whole Drop if **any** of them has glue, empty
  otherwise. With no other variant, the last tracked ladder
  serves as the default. This also handles one variant.

For clarity, expand a Drop of a product below a case to its
terminal glue leaves. For a leaf in a tracked case let `p`
be the longest tracked **ordinary field** prefix, or the
whole enum if none exists. The leaf is paid exactly when
it has not been moved on this word and `p` has some
initialization at this site.

To see this, descend the ladder. An untracked child is
charged under the shallow flag of the enclosing place in
`drop_subpath`. In `open_drop_for_multivariant` the downcast
supplies field **lookups**. The enclosing drop context is
still the enum. At a tracked field recurse with that field
as context. A dead subtree contributes nothing. A static
subtree has no absent descendant and expands completely.
A conditional leaf tests its own flag. The open case
concatenates the results for the children. These rules
give exactly the criterion above. In particular a tracked
prefix with a surviving leaf can have no initialization
on *any* incoming word, through earlier tests inconsistent
with a later written test. Compare the two assignments on
L57 and L66 in `tariff`. In the second function a different
move has made the sibling tracked. This is why simply
filtering a balance for types needing glue is insufficient.

### One table per installation

Use every answer of every **written** test, including after
a known construction or another test on this same place.
For a private tag read in a destruction, use the last case
evidence for this receipt. A direct construction gives its
variant. A written test replaces earlier evidence with its
edge, including the entire complement for a default. Carry
the evidence on a whole transfer and its saved result.
Forget it at a possible mutation of the whole. Unknown
means all variants. At replacement use the old evidence
for the drop and the new evidence for later uses.

For each such private answer keep its list, including the
empty one, or the distinguished whole fallback. Charge the
source position once if any eligible answer has a payment.
Reindex events and cuts by the number of retained predecessors.
A receipt, issue or supplier cannot be a deleted operation.
Two cuts can coalesce without interchanging their frames.
This gives the old position and scope inductions for the
rest of the word. No private answer has created a source arm.

## B and C · Questions outside the pattern

There is no Rust expression `mail.name` in `label`. Ask the
existing questions of `mail` and of each new name, together
with those of its expressible fields. A field move prevents
a use of the whole. A whole replacement can still succeed.
Apply the path overlap and future demand tests of 100 at
the **selected** addresses. A copy can leave a required
address untouched. Disjoint fields can supply different
exclusive addresses. Lifting the insertion from its one
spelling still requires success on every checking arrival.

The earlier substitution argument follows each borrowed
address back through the new installation to this same
selected path. The path belongs to the issue even after
the receiving name has left storage. In `borrow` the last
use of `best` can require the loan of `mail (Some).text`.
No stored field in this grammar contains another address.
Thus this substitution accounts for all additional
suppliers and no demand on an unrelated variant. Ending a
loan does not make a prior move disappear.

## D · Two observations of the table

Read the test in MIR and use the actual downcast and field
indices on each assignment. The definition at every index
and the instantiated type determine its mode and its place
in the declaration order. Read the instruction that supplies
each new local. The erase and install argument above pairs
these with the typed program in order.

For destruction use the labelled candidate scopes of
[21](21-if.md). In the normal elaborated body identify
the fresh discriminant, verify the same candidate and place,
and follow the successor for **each** declared discriminant
value. Use the new flag locals and their actual writes.
Within the candidate spend only its steps. A missing flag,
a different continuation or a repeated payment of an
overlapping field fails the reading. A folded switch still
has the labelled discriminant. Its common list can be empty,
or a projection for the only case. Intersect the flag maps
on return. Any flag subsequently consulted must be common
or freshly determined. The path-specific flags internal to
this destruction belong to this installation and cannot be
used for a later one without a reset.

Induction over original instructions now gives the same
flag effects as in A. Induction over the generated ladder
gives the ordered table. Recover the applicable answers
by tracing the actual receipt backwards through tests,
mutations and transfers. Compare the entire proposed
history, including empty tables, balances and all dates.

For the third reading keep the raw private trails, before
filtering. Reconstruct the last observation and the
ordered charges from the operations. In addition, for each
eligible terminal field ask backwards on every arrival for
the last effect on its tracked prefix. Check presence of
the charge against both this site-wide answer and the
absence of a move on this arrival. Even mutually agreeing
lists cannot thereby lose a live sibling. Recheck whole
fallbacks against all the untracked cases. Check the
root, ordered labels, witnesses and drop occasion again
at the mark.

## E and F · One column, two quantifiers

Keep the enum in one column. A field endpoint prints the
owner, the variant in parentheses and, inside the parentheses,
a slash and the field name or number. Omit the slash and
number for a sole positional field. Append the ordinary
selectors of deeper products. A variant is resolved even
when the pattern uses an import such as `Plan` for `Draft`
in [open](113/postcards.rs). This convention has a unique
reading given the type. The separators cannot occur in an
identifier and omission has just one expansion. A field
arrow and its dot have the links to the subject and the
receiving token. Apply the existing endpoint clearance,
ordering and per-function size conditions to this full label.

At a common contact collect equal nonempty lists once,
in first encounter order. Print a disjunction, keeping the
order within a list and repeating the verb between alternatives
when needed to delimit a sequence. Preserve the empty
possibility separately. The assertions are about **possible
lists**, with no claim that a branch runs. Every named list
has a witness and every distinct nonempty payment appears.
No triangle means there is no payment. A filled triangle
requires a payment in every private answer on every visit
to this dot. All other nonempty cases have a hollow triangle.

The support of any payment and the subset with both kinds
of answer suffice to recompute the ring for every selection
of written ways. Subtract the latter from the former and
test containment of the selection. Thus even a single
selected way need not give a ring. The words and punctuation
recover the set of ordered lists, the notch recovers the
empty possibility where some payment exists and the
selection rule recovers certainty under restriction. Together
with the field labels and the old reading of fork, transfer
and close, this recovers the stated public facts. Private
switch ordinals and branch predicates are not public facts.
