# Which operation does this mark explain?

In [first](115/receiver.rs) the copy of `text` and the supply of
`text.len()` start at the same byte. There is a third operation,
the call at `len`. The copy goes to that call. The result goes to
`show`. Both calls have a sign, and the two signs serve different
purposes. A [calculation](57/first_operand.rs) can have the same
first operand. A case split on the outer operator would leave the
answer dependent on how the value happened to be computed.

## D1 · From operations to positions

Within a visit the identity of an instruction is its index. An
operand names its producer by index. A lifetime end refers to one
issue. Each operation in the [table](../src/steps/page/branch/table/position.rs)
has a role, an occurrence of that role and, where relevant, an arm.
An ordinary written occurrence uses the half-open byte range. A
binding uses its slot. The completion of a call has the callee's
range and its own role. The receiving position of a saved value
names the choice, with an arm for the selected supply. The body
of a block, its last operation and its close have separate entries.
A cut can contain several closes, joins and entrances. Their order
at that cut follows the nested syntax. A table column can have at
most one [entry](../src/steps/page/branch/table/incidence.rs) for a
given visit.

[Collection](../src/steps/page/branch/table/paint/collect.rs)
resolves a mark to those positions **before** folding it with the
marks for other visits. A transfer can pay for its arrow, the two
ends and a sign together. Each part keeps its own evidence. The
position gives the date. A source link alone gives no date and
cannot choose an instruction.

## D2 · From evidence to a local instruction

The [reader](../src/steps/audit/contract/basis/blocks/order.rs)
matches a typed walk to the instructions in order. It checks
operands, references, hidden actions, cuts and exits. It determines
the transfers and their words afresh. Neither the table nor a
position assigned by the writer is an input to this check.

On one history `Event(i)` still names its instruction directly.
For an ordinary event item on a family both accounts use
`At([start,end,op])`. The range is the complete first source
link of **this item**. The final field names the instruction's
[role](../src/steps/history.rs) as spelled in the checked history.
Resolve a key inside the current function, separately on each
participating visit. Even one written call can have different
event numbers on different visits.

Why can there be at most one such event on a visit?

* Each binding token has one entry or initial vacancy. A name
  occurrence has one use of the specified kind in the typed walk.
  An implicit load and its store have different roles. A method
  receiver and the method name belong to different occurrences.
  Repeated arguments have separate token ranges, including captures.
* A call has a single head, including a method name or the bracket
  range for indexing. A construction has a single head. Its fields
  have separate ordinals. A calculation has one operation for its
  whole expression. Grouping adds no second evaluation. The
  discarded value at a semicolon belongs to that statement.
* An ordinary write names its own target. A supply in an arm can
  instead link the entire selected expression. One terminal
  expression supplies one destination. The
  [syntax check](../src/steps/audit/listing/fields.rs) pairs each
  selected occurrence with its receipt. Nested choices that pass
  the same value outward do not insert another receipt on that
  expression. A later installation of a saved input has its own
  target. There is one return on the visit.
* A compiler reborrow inside an adjustment belongs to its operand,
  with its own evidence and date in the history. There is no second
  evaluation of the operand for that reborrow. If an operation
  requires a separate mark, it must have its own evidence.

This uses the current restriction to visits that do not repeat a
written operation. A future walk with repeated evaluations will
need to account for that multiplicity before folding the visits.

The [contract](../src/steps/audit/contract.rs) checks that a key
for a transfer or sign resolves to just one local event. Dots also
carry the column. The [family](../src/steps/audit/marks/branch/family.rs)
checks exact support, changes and destructions. After looking up
an item the reader still compares the sentence and **all** its
numbered pieces, with every row of a multiline range. The
[mutation tests](../src/steps/audit/tests/paths.rs) change just
the role, just the extent or the entire key in either direction.

## Other addresses

Some facts have their own narrower domain. A token offset in one
of these domains can be read back without selecting among enclosing
expressions. The [wire format](../docs/element-ids.md) gives the
fields and mask convention.

| Use | What distinguishes two things on the same text |
| --- | --- |
| Call sign, product, input field | The subject tag selects a call or product. Its port names the head. The [writer](../src/steps/page/branch/table/labels.rs) checks that one port key gives a single head range. The reader checks the resolved path, build and field ordinal. |
| Replacement and separate receipt | `Prior` identifies the old occupant's destruction. `StoreAt` identifies the separate installation at that target. Each target token has at most one of each. A read from the same place still has its own key. |
| A borrow and its end | The issue is the borrowing use of its source token. `DirectAt` includes its direct return. A separate return has an issue and an anchor. Alternatives can also require a supporting bit or an explicit pair of issues. The [payments](../src/steps/audit/marks/branch/family/payments.rs) still have to account for each local end, including simultaneous ends. |
| A choice and its subject | A choice has one keyword and one test. Its arm ordinal separates the ways. A tested result names one producing call. An arm-specific drop also names the arm. The assignment and test tables retain the entire choice range. |
| Storage and closing marks | A column and the visit identify the closing slot. The history gives the run of ends and its witnesses. A shared closing brace cannot select a column. |
| A cited action | The [census](../src/steps/audit/occurrences.rs) uses the kind of change and the entire site on each visit. It counts the visits before any comparison with the proposed edit. A gap uses its checked insertion position. |
| Layout, colouring and omission | A row can collect many things. Range queries collect the names inside a link or a test. The call or construction selected for omission has a separate role. No row or containment query chooses the event for a transfer. |

## E and F · Reading the two results

In [push](115/receiver.rs), follow the arrow from `piece` to
`len`. Its `Read` links the receiver. The `Save` on the receiving
sign of `push` starts at that same byte and ends on the next line.
Its second link selects `push`. On the other arm the sign links
the literal. The [page test](page/choices.rs) checks this
distinction on both a method and free calls. The example needs no
new operation or syntax in either history.
