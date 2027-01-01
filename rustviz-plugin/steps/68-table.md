# One picture for all the visits

The [switch to this table](68-picture.md) uses the finished
[page of 90](90-joined.md). Its statement below records
the earlier construction. In particular see the switch
for inline edit dates and the rule for chains of calls.

Take [a common read](66/common_reads.rs). On just one visit
the read of `n` on line 9 costs `p` its use. Which visits
get the dot? All of them. Which lose that reference **there**?
Only the one.

In [three arms](68/teams.rs) two arms borrow `red` and owe a
single return between them. But at one call in
[duplicate](68/several_ends.rs) each visit owes two returns
to `a`. In [maybe](68/changed_base.rs) both visits pay the
owner `a` at the last use of `p`. Only one pays with an
arrow. And in [waiting](68/separate_needs.rs) a reservation
and a named reader explain the same line. The reservation is
certain. The named reader is possible. All four distinctions
are projections of one relation.

## Statement

Fix the language, bounds and hypotheses of
[68](68-receipts.md), including edition 2024 and the
interpretation of an ordinary visit. A, B, C and D1 are
unchanged. This step specifies the **joint obligations** for
D2, E and F. Given the complete family of histories in this
language, there is a finite ordered account of the marks,
including each of their parts and the witnesses for each
statement. There is a layout before shortening. The allowed
shortenings preserve the account. Projecting on any visit
recovers just the obligations of that visit, in the stated
order. Some of their statements concern several visits even
in this projection.

The [construction](../src/steps/page/branch/table.rs) is
exercised independently of publication in this step. Both
constructions use the order of simultaneous returns. The
painter still supplies its old dates to that rule. The table
uses the occurrence keys below. The page checker is unchanged.
The existence claim concerns the specified account under the
size and geometry hypotheses. This distinction matters. A
checker rejecting every page with a misplaced dot could still
reject every page.

## Incidence

Let `V` be the ordered list of leaves of the ordinary choice
tree. A row of the table is one leaf, including any choices
after a join. A witness is local to a row. Two rows can
have different operation numbers for the same written action
and the same number for different actions.

An occurrence has a key and a finite partial function on `V`.
Write `[x]` for its domain. In the
[implementation](../src/steps/page/branch/table/incidence.rs)
the bits of `On` index the entries in increasing row order.
For a present bit, the number of smaller set bits gives the
unique corresponding witness. Inserting a repeated bit is
an error. When one row can owe several instances of a kind,
number them within that row before taking the union, or keep
the ordered list as the witness for that row if the claim is
about the collection itself.

A position `p` is a written operation, including one without a
visible mark. Let `C(p)` be its domain. Each part of a mark
has its **own** key and domain. Gather a part by restricting
the rows to those with the corresponding obligation, keeping
the witness from each of them. Then

* the part is present exactly for a nonempty domain,
* two obligations share a part exactly for equal keys,
* the order is the extension of the row orders described
  below, and
* a predicate of arrivals at `p` is certain exactly when
  all of `C(p)` supports it. To conjoin two such predicates
  with one qualification require equal domains. Otherwise
  keep separate qualifications.

In particular neither the presence of an enclosing dot nor a
common label supplies the domain of a part. These rules concern
the predicates being asserted. “You can't use `x` here” is a
conclusion about **one proposed edit**, for which a single
counterexample suffices. It does not assert that the use
fails separately on each arm.

## Positions

Consider the expansion of the written program in evaluation
order. Use sequential composition for operands and for blocks.
Within a choice put the test, a split, one list per written
arm with its own entrance, and a join. Use a list even for a
bypass. Give an explicit close to each block. Put a question
at each written break. Every visit takes the restriction of
this expansion to its selected arms.

An [operation key](../src/steps/page/branch/table/position.rs)
has an enclosing arm if any, a role, and the declaration
or token range determining that role. This includes distinct
roles for reading and storing at a compound update, and for
completion of a use of reference arguments and delivery of
the result of the same call. Use the construction and field
position for an immediate component, the producing expression
for the death of a discarded temporary and the choice for the
death of a tested temporary. Distinguish the entrances by
their arm indices even for empty arms. In the language of 68
there is at most one break starting on a given line. Use its
byte in the normalized source. An extension to several
statement positions on one line must use their distinct bytes.

**Occurrence lemma.** Before grouping consequences there is
one occurrence of each such role on every visit to its
enclosing list and none on the other visits.

For a primitive this follows from the typed expression
correspondence of 19, 36 and 43. Two uses of a name have
distinct token ranges. The implicit read of an update has
its own role at that token. The separate marks of a product
refer to distinct component positions. An inspection or
retirement is attached once to its declaration. Sequencing
concatenates expansions, preserving both uniqueness and the
domains. In a choice the induction hypothesis applies to
each arm with its own list of visits. The test and the
continuation have the whole domain. The 2024 destruction of
a tested value on failure of `if let` belongs to the selected
arm, while the analogous destruction for `match` belongs to
the continuation. A supply on an arm and a store after the
join are separate occurrences. A literal address gets a
supply position of its own, even when there is no producing
instruction for it. A destruction conditional on the presence
of an old occupant is a consequence at the write or close.
Counting it as an unqualified operation would make the lemma
false.

At a common instruction cut order the intervening boundaries
by their terminal byte before the next instruction. Close a
block before a join ending there and nest equal-ended joins
inside out. An entrance follows the selecting split. These
rules give exactly the restriction of the expansion, by the
nesting of the written scopes. In particular the close of
a block returning a value can precede the continuation
receiving it.

**Order lemma.** Put an edge between each consecutive pair on
each row. The expansion in written arm order extends these
edges, so the graph is acyclic. Remove a minimal key repeatedly,
breaking ties by first appearance in the ordered rows. This
gives a deterministic extension. Projection onto a row retains
all its consecutive edges, hence its entire order. The
[scaffold](../src/steps/page/branch/table/structure.rs)
identifies the parent list by its enclosing arm. It checks
that the entrances partition the split and that every list
has its whole domain through the join. This description
requires a complete structured family. It would be false for
arbitrary strings of actions with a shared alphabet.

## Marks before packing

Give each delivered operand the consumer that names it on
its row. The [delivery relation](../src/steps/page/branch/table/delivery.rs)
is functional by A. Following it leads forward to a use,
a destination or the unique discard. A saved operand retains
its identity through a block or join. Use a binding port for
an operation on a name, a call or product sign for the
corresponding producer or consumer, and special ports for the
caller and a literal. A transfer pays both endpoints and
the directed arrow. When two endpoints are the very same
column, the one dot has both jobs. A port alone pays a dot
or sign.

Here is the disposition of the instruction families. The
[ordinary rule](../src/steps/page/branch/table/marks.rs)
runs **after** gathering the demands on all the operations
and **before** trying to shorten the drawing.

| Occurrence | Account |
| --- | --- |
| Entry or declaration without an initializer | Transfer from the caller or a single empty dot |
| Use of a place | Transfer to the consumer, or the dot of a test, mention, calculation or discarded use as specified below |
| Borrow | Transfer to the receiving name or call. Account for its end separately |
| Load and store | Use the pointer's dot with its star and retain the set of possible objects. Use two stops for a copy with intervening expiry or a coincident object or pointer |
| Call result | Transfer, sign, or the scalar and unit conventions below |
| Construction | Assembly with each contribution, then whole result. The written constants are part of the assembly |
| Save, installation, return | Supply by the actual operand. Give an interrupted delivery both boundaries. Supply a literal or computed result without inventing a source binding |
| Death | Last stop of a temporary or the old occupant's part of the installation or close |
| Completion, inspection, retirement | These can owe releases. They give no extra transfer of the value |

Scalar operands used only for arithmetic have no separate
transfer. A read that first conflicts with an outstanding
receipt on **any** row owes a dot on **every** row of that
position. A load always owes the star. The transfer of a
scalar call result straight to another call, a discarded
scalar result and the final implicit return of unit give
no extra mark under the existing key. The input signs of
the call are still due. A chosen scalar argument has the
sign of the selected supply even if no named supplier owes
an arrow. Keep the operand of every computation in the
history, including those covered on the page by its result.

For an assigned choice use a separate result column when
the destination is occupied on any approach or receives
another installation within the expression. Otherwise its
own column suffices by induction up to the join. An ordinary
delivery of a name on an arm and a final installation after
the join can thus have different supports. For the implicit
test temporary use the calling sign and also, exactly when
destruction is due, the column of the tested result.

**Uniformity.** Fix a position. The role and the ports just
described agree throughout its domain. Proof by induction
on the consumer context. A callee, field, declaration,
pointer occurrence, test or outer return fixes the consumer
syntactically. A type fixes whether a result moves, needs a
drop or has a separate sign. At a conditional operand use
the written choice to identify the common destination and
the arm to identify its supplier. At the receiving operation
use that destination, never the supplying instruction number.
Looking backwards through an installed reference can give
different objects. These enter the cited names at the pointer
port. They cannot change **which** port it is. Decisions
about a shared column, two separate stops or the need to
show the arithmetic read were already made for the entire
domain. This proves the induction step even when a read
invalidates only one incoming receipt.

## Consequences

At a named destruction record the old occupant on precisely
the paying rows. The key is the following write in the
same column or the closing position and departing name.
A projected destruction has its own position and belongs to
the following store. The initial value, replacement or
discard is recovered from the history by its receipt even
when another operation, such as assembly, intervenes.

For a loss of usability the witness includes the receipt,
the obstructed issue and the first obstruction. Several
receipts can have the same obstruction. Keep them all.
The [visible stop](../src/steps/page/branch/table/stops.rs)
can be a consumer's receiving dot on a supply, the stop of
an activation, or a closing dot. Determine it from the actual
installation or issue. A change in `x`'s column can settle
a loss in `p`'s column. The stop does not acquire a second
use of `p`. A cause on a different arrival can neither
pay nor invalidate this receipt.

In [second](68/repeated_borrow.rs) the borrowing transfer
which prevents a further use of `p` also installs a new
reference **at that dot**. No stroke of the old receipt
continues below it. Partition losses by whether that stop
in that column installs a successor to the receipt. A
`Store` through `p` replaces its referent and can never
supply that successor, even on the same column. Only
the uncovered losses can cut the outgoing stroke. The
obstruction itself is recorded in both cases.

Use the [order of simultaneous ends](68-releases.md) within
each operation. Its well-founded measure inside a cyclic
set of **names** is depth along the actual issues. In a
series with the same dependency layer, owner, access and
sender role, count occurrences on each visit in this order.
Identify by series, ordinal and reason. Retain the actual
issuing operation and witnesses from every contributing
row. An actual returning transfer is a projection of this
column, as opposed to an additional end. This gives the
owner's domain and the arrow's domain separately. A storage
end contributes instead to the retiring pointer's close.

For completeness, suppose consecutive obligations on a row
gave rise to a cycle in the union. Different positions are
impossible by the order lemma. At one position every edge
strictly increases the ordered series or advances its
ordinal, by the simultaneous-ends lemma. Refining the key
by reason cannot add an edge at equal series and ordinal,
since that pair occurs only once on a row. This rules out
the cycle. Conversely deleting absent parts recovers the
strict series order and consecutive ordinals on each row.
In particular two occurrences on the same row cannot be
identified just because they would give the same sentence.

Take [what remains](../src/steps/page/branch/table/consequences.rs)
after all the ends at the position. For each owner and
each of the two places, the binding and its referent,
insert an issue on generation and remove it at its end.
The interval lemma of 68 gives exactly the outstanding
issues by induction. Test the result even on arrivals
owing no such end. Keep next installations per departing
name, independent demands of the readers before activation,
and the actual uses, lifetime needs and waiting operands
surviving a storage end. A stored alternative keeps its
own witnesses even when the other arm has a reason with
the very same words.

## The two quantifiers at a break

Take `C` at the written edit. The preceding dot can have
another domain.
For each slot in scope take the answers of **all** these
rows. They have a common permission by B. Keep the
different local premises. An empty place, a previous move,
a first conflicting operation and an additional interference
are distinct reasons. An interference can be witnessed on
another arm. Its row number belongs to that witness even if
the proposed use is absent there. When reporting that an
operation happened on all arrivals, compare `C` with the
occurrence of that operation. The rows on which it first
invalidated the reference may be fewer.

For a usable reference take actual targets by declaration
and keep the supplying receipts. For restrictions take the
[keeper index](68-words.md) of each demand and the weakest
description justified throughout each carrier's own support.
A parameter's lifetime can subsume that name's local need on
the same visit. Keep both witnesses. Preserve all modes,
including a pending activation in a different mode from the
readers. Take the latest demand within each arrival before
combining dates. Count distinct issues within a row before
using the plural. These are
[separate projections](../src/steps/page/branch/table/questions.rs)
of the same table. A possible assignment or use in the
source and a permitted **additional** assignment or use at
the edit are different predicates. One possible conflict on
a continuation suffices to withhold the latter.

## Existence and shortening

First form the unrestricted account. Walk the written lists
in order. At each position take the ordinary transfer or
standalone mark, the series of simultaneous payments and
the stop effects above. At a close take the departing
declarations in reverse order with their respective
destructions and storage ends. At a split copy the incoming
state of each row into its selected list only. At the join
reunite the lists by row, retaining the separate states. The
entrance partition proves that exactly one state comes back
for each entering row. Induction on this traversal shows that
updating a column only on the contributing rows and taking
the meet on the entire passing set gives exactly the common
ink. In particular on rows without a payment the previous
state is still a premise. At a break use the separate answer
of B. Inside an unsettled transfer use the settlement rule
of [47](47-beside.md).

This gives a finite list on each arm, independent of any
choice of spacing. A fixed column in a list can be laid out
using one lane for itself in the absence of a split, the sum
of required child widths at a split and their maximum for
sequential composition. At a split reserve one lane even for
an empty arm of a continuing column. Keep an explicit
control fork if no continuing column exhibits the complete
choice. The argument applies separately to that control
column. The widths are finite by structural induction. Give
one level per successive independent mark, separating
conflicting tracks and reserving the shoulders and clearances
of [38](38-ink.md). The order is an extension on a finite
set, so the required sums on a printed row exist. Apply the
page bounds to the actual result. As elsewhere an exceeded
bound gets its notice. Choosing these levels cannot create
a new semantic obligation.

Only now [ask to share a level](../src/steps/page/branch/table/packing.rs).
Each candidate has a common domain and a single proposed
placement justified on **all** its rows.

* A final group of column inputs on one row may show a
  direct return at the last input. Require an input at
  every intervening event, all going to this call, no move,
  intervening expiry, question or close. For a reservation
  or exclusive loan require immediate completion. The
  argument pays its own issue and end. The last affected
  dot dates the restoration of its owner. The two positions
  need not coincide.
* Give a forwarded result the input sign only at that very
  call, on the same line and with an uninterrupted input.
  Alternatively group successive result signs, retaining
  their identities and the order of the chain. An
  intervening departing name prevents the grouping.
* Use a fresh column for a product only with an uninterrupted
  sequence of inputs, assembly and first installation. Its
  final contribution can also receive the whole on that row.
  Otherwise the product has a numbered sign.
* At a brace one level may take several plain departures
  but at most one potentially destructive departure.
  A storage end with surviving needs has a level to itself.
  Thus even destructors on disjoint visits have an unambiguous
  order wherever more than one occurs.
* The two tips of [28](28-fresh.md) are one call with two
  different owners on disjoint visits. The one call accounts
  for the common stem. On each visit exactly one tip remains.

Each rule retains the parts it groups, including their
original positions, links and effects. Its clearance test
excludes an intervening obligation to show a different
state. The original positions order the parts on expansion.
Failure of a clearance test leaves a legal separate placement.
Thus shortening neither creates a premise for another row
nor requires the presence of an optional mark to align two
unrelated operations.

## All arrivals at a level

The [schedule](../src/steps/page/branch/table/schedule.rs)
takes one item per ordinary mark, return and departing name.
Each item names a carrier. An assembly can name its last
input, a return can name its own argument and a storage end
the departing name. The two tips have one carrier. A group
of departures names its first member. All other contractions
are of signs. An input can carry its result, or a result can
name the consuming call's result. An input carrying a sign
is a column transfer. It cannot name another result. A chain
of signs therefore follows consecutive consumers to a final
carrier. This proves termination in every case. The common
domain and enclosing list are preserved at each step.
Consequently each item reaches exactly one level. Display
the levels by the original order of their carriers.

At a level and column there are three sets. A dot touches
the column. A conflicting action on a different column
can cut it without touching it. A later input can also date
the restoration at a direct return, even when both pieces
of line have the same ink. Collect these sets separately.
Let `C` be all rows crossing this level, `U` their subset
in at least one of these sets. Let `s` be the incoming
local state, allowing absence. Then

    s'(v) = effect(v)   if v is in U
          = s(v)        if v is in C outside U.

Here `effect` is the final state after the ordered local
payments, so the definition applies even when an input
also bears its own return. A loss borne by a successor
receipt has already been excluded from the set of cuts.
Take the meet on `C`. Thus an owner whose return is certain
can touch every arrival even when the sender touches just
one. The formula applies afresh to the next level. A call
to the painter still owes the actual local effects and
the settlement boundaries. The table specifies which
contributions they must supply.

## At an entry

The construction accepts a row with an entry number, a
history and its first paid instruction. The ordinary adapter
chooses one tree and zero throughout. More generally suppose
the paid part is a complete piece between two cuts. Keep
the turns, closes and questions of that piece, including
ones before its first instruction on the initial cut. Include
the events of any earlier suppliers in the prefix. A prefix
event can witness a reason, including the receipt of a still
outstanding loan. It cannot be charged again. An end charged
inside the piece can have an earlier issuing instruction.

In the order of simultaneous returns use `(row, id)` for
such an earlier issue and the ordinary site for a new issue.
The former may come from the very same token twice on
one row. Parent links within a prefix go towards smaller
local indices. A prefix issue can have only prefix parents.
Links among new issues respect the written evaluation order
as in 68. Thus the union still admits the strict postorder.
Filter the ends at the initial cut **before** counting in
each series. This proves the incidence and ordering lemmas
for a retained prefix with all the demand and end witnesses
of the acyclic language. In particular they require no
single choice of incoming receipt at the entry.

The caller owes the complete list of rows reaching each
piece. An edge to another entry would also need both
endpoint incidences, a relation between them and the
substitution of suppliers at the destination. A bit position
can have different meanings there. No theorem about cycles
or demands without an end in the history is used or proved
here.

## Scope of the inverse

Erase the absent parts on one visit and expand the groups.
The occurrence lemma recovers each primitive in order.
The series lemma recovers the individual payments. The
stop relation gives each old occupant, installation and
loss its original witness. Restriction of a partial function
to a singleton retrieves precisely its local value, including
a list of several demands. Applying this observation to every
role proves both coverage and absence of extra occurrences.
Taking the union of the recovered incidence pairs gives
back the whole account. For a joint statement apply the
indicated quantifier to this union. One local statement
alone may fail on every other row.

This is an inverse for the obligations before rendering.
The visible inverse additionally requires recovering the
endpoints, measured pieces, sentences, token links and
supports from the actual page under the public key, as
in [43](43-contract.md) and [51](51-answers.md). The
independent reader must derive its premises from the
contracts. Neither the visit sets computed here nor the
success of the comparisons in the tests are premises
available to it.

## Size and the transition check

Use the bounds of [67](67-carriers.md) and [68](68-receipts.md)
before constructing any columns. There are at most 64 rows.
The position graph has at most one vertex per input occurrence
and at most one incoming edge for each occurrence after the
first on a row, counting even the parallel edges. Each release
uses one further incidence. Each occupied bit has exactly one
witness or one list of witnesses. Counting the lists, let `n`
be the total length of the expanded histories, including
answers, premises, slots at closes, and breaks. Ordinary
occurrences, their contacts and carrier links use `O(n)`
space. There can also be lists of issues still held at
another issue's end, and of demands surviving a retirement.
Charge these lists to ordered pairs of occurrences. Even
without sharing such lists the table has `O(n²)` entries.
The alignment and carrier walks are iterative. As in 68 an
overlarge drawing loses the one function.

The [projection tests](../src/steps/page/branch/table/tests/projection.rs)
restrict the construction to each row. They check the ordered
events, ends, readers, next assignments, losses and the
premises at the breaks. A separate
[transition test](../src/steps/page/branch/table/tests/comparison.rs)
locates the old dots and transfers by their evidence, and
compares their placement, cuts and domains to the expansion
of the common levels. These are finite experiments. In
particular a match with the old drafts cannot serve as a
proof of the visible inverse.
