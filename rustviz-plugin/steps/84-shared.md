# Shared files on steps/80-short

This is the list over steps/67-evidence before the joins. New
modules and examples are omitted from the list. Paths in the
first table are relative to rustviz-plugin/src/steps. An entry
without an extension here is a Rust module file with suffix .rs.

| Existing files | Reason |
| --- | --- |
| paths, history | Keep implied decisions on the same visits as real ones. Add the two arm labels, operations on Booleans and events for a lent result. |
| written, written/branches, written/borrowing | Dispatch from the shared expression reader, pass the enclosing result position, count reachable alternatives and recognize immediate loans including is_empty. |
| values | Evaluate only the selected side with the common arm machinery. Hold earlier arguments. Close temporaries at the ends of operands, arms and scopes. |
| arithmetic, lowered, lowered/borrowing, lowered/flow, lowered/flow/conditions | Decode Boolean negation and read the decision at each actual switch, including the decisions implied by one edge. Admit private loans accounted for by the separate instruction reader. |
| replay/mod, replay/outline, replay/control | Connect each assignment and switch to the operand it finishes. Read through the destruction prefix on the chosen edge and keep the actual cut. |
| replay/places, replay/questions, replay/runtime | Check physical initializations, including early writes. Follow the extended dependency of an earlier silent read. Spend only physical choices on the drop graph. |
| replay/loans, replay/loans/calls, replay/loans/format, replay/loans/relations | Keep the compiler issue, region and actual argument of an unnamed owner. Require its absence from the named roots and check an earlier call argument through choices. |
| page/branch, page/describe | Factor only owed marks and cuts. Allocate every temporary across all visits. Associate receipts, loans, earlier reads and ordered ends with their own occurrences. |
| page/model, page/project, page/layout, page/layout/flow, page/svg/mod | Keep the same fork and key. Give each incident stroke its own access, allow several ending columns and keep the separate dates of loans and destructions. |
| words, barriers, barriers/expressions | Describe right and skip and the end without glue. Stop announcing an obstruction where the operation is now admitted. |
| audit/listing/cost, audit/listing/routes, audit/listing/fields | Recount reachability and verify the selected HIR operands and operators, including the inputs to the independent scope check. |
| audit/contract/basis/blocks, audit/contract/basis/blocks/arms, audit/contract/basis/blocks/order | Reconstruct cuts, operand identities, bypass results and implied choices from the written occurrences. |
| audit/contract/basis/chains, audit/contract/basis/conflicts, audit/contract/basis/coverage | Distinguish private owners from named state. Check the demand of a pending argument throughout the intervening choices. |
| audit/contract, audit/contract/arms, audit/contract/subjects | Derive all the corresponding words, dates, transfers and columns. Require the tested enum to end before its inputs. |
| audit/mod, audit/code, audit/captions, audit/marks | Recover the set of forks before checking source coordinates. Separate the keys for producers, loans, calculations and their ends. |
| audit/marks/branch, audit/marks/branch/family, audit/marks/branch/family/payments, audit/marks/branch/lane | Check leg order, masks, agreement of full borrow sites, ending columns and the incident access on each visit. |
| audit/barriers, audit/barriers/expressions, audit/speech | Derive the available notices and read back the new sentences. |
| mod, audit/tests, audit/tests/paths | Update isolated test records and add checks of changed pages and histories. |

Outside that directory, paths in the second table are relative
to the repository root.

| Existing files | Reason |
| --- | --- |
| rustviz-plugin/steps/check.rs, branches.rs, conditions.rs | Register tests, compare the full ordinary drop list, require consequences to have one continuation, and require the newly admitted bodies to draw. |
| rustviz-plugin/steps/page.rs, page/key.rs, page/notices.rs | Register page tests and check the revised key and notices. |
| rustviz-plugin/steps/show.py, rustviz-lib/src/key/key.html | Explain the ways in the viewer and drawing key. A calculation can need a read dot. |

The anonymous receiver work adapts the straight-line implementation
in steps/20-lists (a6a1ead88). In particular the occurrence recognizer,
the distinction between producing and lending, and the delayed unit
receipt came from that work. The checks and placement now allow a
different set of live owners and physical endpoints on each way.

## After steps/68-receipts

The join at 59521f37e takes the incoming changes as a group. It
keeps the common count of conditional paths, the single notice
for an omitted function, the distinction between local and
private loans, and both sets of tests. Further changes to files
already on one of the two branches are below. As in the first
table these paths are relative to rustviz-plugin/src/steps.

| Existing files | Reason |
| --- | --- |
| replay/loans, replay/loans/activation | Keep a pending private operand even when the input issues no loan. Check each reservation and its activation separately from how long the restriction on a base survives. |
| page/describe, page/describe/loss, page/branch, page/branch/releases | Allow a reader to finish on entry, keep the activation of a changed base, and record which visits lose a right while crossing a common stroke. |
| page/model, page/project, page/layout, page/layout/flow | Give a function sign an unambiguous date and position if a returning arrow cannot date a loss. |
| words, words/across | Say that Rust checked the place at the start of the call. |
| audit/contract, audit/contract/basis/permissions, audit/contract/loans, audit/contract/loans/conflicts, audit/contract/statements | Recover readers at reservation and the consumed operands. Account for conflicts after an earlier replacement. |
| audit/mod, audit/captions, audit/marks, audit/marks/branch, audit/marks/branch/lane, audit/tracks | Find a needed sign on all arrivals. Read the date before placing the loss. Follow every arrival at a partial release. |
| audit/speech, audit/speech/across | Check the changed words and links. |
| audit/tests/paths, audit/tests/short_circuit | Try missing uses and edited signs. |

The integration tests in rustviz-plugin/steps/short_circuit.rs
and page/short_circuit.rs also cover these additions. The
independent argument and examples are in 82-short-receipts.md.

## Public reader

All paths here are relative to rustviz-lib. The inventory in
src/lib.rs now decodes the LetChain notice. tests/common/page.rs
checks it and applies the same two-end rule to a tested result
and a lent operand. tests/common/page/loans.rs reads links to
multiline legs and checks at the start of a call. tests/corpus.rs
and tests/delivery.rs update the expected witnesses and the
four counts which rose. The latter registers the separate
short_circuit tests. See [84-public](84-public.md).

## Joining 75-choices

These are the integration edits, excluding files taken unchanged
from a parent. The new module audit/witnesses/holders/bindings
checks the limit set by a replacement or retirement.

| Existing files in src/steps | Reason |
| --- | --- |
| written, written/borrowing, barriers/expressions, audit/barriers/expressions | Preserve all three kinds of input, including a written address, a converted reference and a temporary. Keep the entire operand span. Recognize the str predicate. |
| history, values, values/carriers, values/choices/edits | Keep each installation and its possibly plural set of required arguments. Keep the first name of the returned address for later writes through it. |
| lowered, lowered/borrowing, lowered/temporaries, lowered/transfers | Account once for a loan of a clone used as a slice. Retain the order of the definitions, with one installation of a private pointer. |
| replay/mod, replay/outline, replay/boolean, replay/control | Follow the choice of supplier, final writes and calls. Compare waiting holders by source occurrence across continuations. |
| replay/loans, replay/loans/calls, replay/loans/relations, replay/loans/pointers, replay/loans/contents, replay/loans/conflicts, replay/loans/format | Use the reaching assignment for each late use, conversion and argument. Retain separate compiler evidence for each one. Check both input and result lifetime commitments. |
| page/branch, page/branch/gaps, page/describe, page/describe/loss, words, words/across | Join the owners required by calls across the actual visits, including replacements and the date of the activation. |
| audit/contract, audit/contract/basis, audit/contract/basis/blocks, audit/contract/basis/blocks/arms, audit/contract/basis/conflicts, audit/contract/basis/coverage | Check deliveries, conflicts and holders. A temporary can have a restriction without a replaceable slot. |
| audit/contract/loans, audit/contract/loans/conflicts, audit/contract/references/claims, audit/contract/references/claims/ends, audit/contract/statements, audit/contract/statements/suppliers | Check the reason, owner and wording for an end or loss, even when a call borrows a private value or a pointer was replaced. |
| audit/listing/cost, audit/listing/fields, audit/listing/fields/temporaries, audit/witnesses, audit/witnesses/holders, audit/witnesses/holders/lifetimes | Recover the call sites, edge identities, private loans and actual dates of each installed value. |
| audit/marks/branch/family/gaps, audit/speech, audit/speech/across | Read back the combined links and explanations. |

In rustviz-plugin/steps, check.rs provides the one-definition
assertion for chosen, coercions, fields, indexing, mutable_results
and shared_results. temporary_loans uses the separate private
issue ledger. page keeps both parents' tests. short_circuit
exercises the new lessons and checks the edited programs.
page/short_circuit counts each issue tied at a loss.
docs/element-ids.md describes the combined evidence.
In rustviz-lib/tests, common/page, common/page/loans and
common/page/loans/edits read the combined public links and
isolate competing issues of the same owner in compiler edits. delivery/short_circuit supplies
the new lessons to the public edit check.

## Joining 75-roles

In src/steps the two logical positions and the initial
negations of a condition are identified in roles and checked
in audit/roles. roles/rules and steps/75-roles.md route them
to the value reader and send an address to its own reader,
including when it borrows a produced value. written,
written/boolean, written/branches and written/borrowing use
this table. audit/tests/positions changes each such role
without changing the page.

## Joining 20-joined

These are the files reconciled between the two parents or
changed for the combined rules. Unchanged files from the
lists branch are available through the second parent. The
new module audit/storage checks that a loan and the matching
end are in order and agree about destruction.

| Existing files in src/steps | Reason |
| --- | --- |
| mod, barriers/expressions, audit/barriers, audit/barriers/expressions | Keep both sets of registrations and retire notices for the expressions now accepted. |
| written, written/boolean, written/borrowing, written/branches, written/construction, written/format, written/views, roles/rules | Dispatch an actual element, view, printed input or comparison operand in its position. Keep each nested choice in the same count. |
| history, values, values/carriers, values/choices, values/enclosed | Combine the requirements of references and contents in one installation. Preserve the occurrence and lifetime of each saved value. |
| lowered, lowered/borrowing, lowered/temporaries | Verify storage on each visit, including addresses of addresses, promotions and private owners. |
| replay/mod, replay/outline, replay/boolean, replay/construction, replay/control, replay/places | Follow actual operands through the selected calls, calculations and constructors. Consume ends before the next choice. |
| replay/loans, replay/loans/activation, replay/loans/calls, replay/loans/enclosed, replay/loans/format, replay/loans/pointer_arguments, replay/loans/pointers, replay/loans/relations, replay/loans/views | Verify the active definition, interior lifetimes and call argument on the walk that visits them. Combine restrictions and find the last holder at the right date. |
| page/branch, page/branch/after, page/branch/gaps, page/describe, page/describe/construction, page/describe/loss, page/describe/results | Describe surviving loans and losses through lists. Date each release by the next assignment to the name. Include calls waiting on a private loan. |
| page/layout, page/model, page/project, words | Fit temporary owners and their marks in the existing columns. Keep step 68's wording for later writes. |
| audit/contract, audit/contract/basis, audit/contract/basis/blocks, audit/contract/basis/blocks/calls, audit/contract/basis/blocks/operands, audit/contract/basis/blocks/order | Check each operation, loan, consumer, end and result before reading the picture. |
| audit/contract/basis/chains, audit/contract/basis/conflicts, audit/contract/basis/contents, audit/contract/basis/coverage, audit/contract/basis/family, audit/contract/basis/intervals, audit/contract/basis/permissions | Derive each interval and conflict from its installation. Combine intersecting intervals across direct and contained lifetimes and across visits. |
| audit/contract/conclusion, audit/contract/loans, audit/contract/loans/conflicts, audit/contract/references/claims, audit/contract/references/claims/basic, audit/contract/references/claims/ends, audit/contract/statements, audit/contract/statements/suppliers | Recover the end, remaining requirements, next write, edit or loss independently. |
| audit/listing/cost, audit/listing/fields, audit/listing/fields/temporaries, audit/witnesses/holders, audit/witnesses/holders/lifetimes | Read selections, receiver and argument positions, scopes and lifetimes from compiler evidence. |
| audit/mod, audit/captions, audit/marks, audit/marks/branch, audit/marks/branch/family, audit/marks/branch/family/gaps, audit/speech, audit/tracks | Check the combined sentences, links, times and order on each leg and at a join. |
| audit/tests, audit/tests/answers/sentences | Retain the two sets of changes to copies of the evidence and the page. |

In rustviz-plugin/steps, 75-roles.md records the position of
an array element. check.rs, branches.rs and page/notices.rs
register the combined expectations. lists.rs and methods.rs
check the exact loans behind a reservation. In rustviz-lib/tests
the common/page, common/page/loans and common/page/loans/edits
modules follow loans inside lists and calls using the same
public links. delivery.rs counts and names the combined
examples that reach the library.

## After the join with lists

See [84-macro-inputs](84-macro-inputs.md) for the reasoning.

* expansion, written/format, written/branches, lowered/flow/conditions,
  audit/listing/routes and audit/contract/basis/blocks/operands
  read the expressions in a macro argument, including negation.
* lowered, vectors/instructions and vectors/instructions/boxed
  account for storage ending on different edges.
* formatting/instructions, replay, replay/boolean keep every possible
  write of a printed argument and check the one on each visit.
* replay/loans, replay/loans/enclosed and values/choices use the
  continuation of the actual test for loans kept in a list.
* audit/marks checks the activation of a method on a temporary.
  The step and delivery tests in short_circuit and the changes to
  private evidence in audit/tests/short_circuit cover these inputs.

## Value positions for a copied element

The new replay/elements, page/describe/elements and
audit/elements modules handle the address, its presentation
and the independent check. [84-elements](84-elements.md)
states the argument. The changes to shared files are as follows.

* history, written and written/branches give an unnamed copy a
  calculation operand in the existing position table. A direct
  installation still supplies the original Write.
* lowered, replay, replay/outline, replay/loans and
  replay/loans/pointers admit and date the actual dereference
  into a private place. values/choices keeps the loan through it.
* words, page/describe, page/describe/results, page/branch/after
  and page/branch/releases use the actual brackets and handle
  other loans still present after the copy, including on a branch.
* audit/mod, audit/listing/fields, audit/witnesses/holders,
  audit/contract/basis/blocks/operands, audit/contract/basis/chains
  and audit/contract/basis/coverage match the call, its consumer,
  date and obligations to compiler evidence.
* audit/contract, audit/contract/loans, audit/contract/references,
  audit/contract/references/claims, audit/contract/statements/suppliers
  and audit/speech require the copy, its own input, and a
  separate end. audit/marks/branch/family/payments and remaining
  match the end and any surviving borrow across visits.
* audit/tests and audit/tests/short_circuit change the words,
  spans, dates and payments in copies. The step and delivery
  tests in short_circuit check the actions, legal edits and
  wording. rustviz-lib/tests/common/page/loans identifies
  multiline bracket expressions using the two visible panels.

## Successive choices

| Shared file | Reason |
| --- | --- |
| src/steps/audit/marks/branch.rs | Limit the check of sibling order to their interval, even for a choice with no upper ring. See 84-order. |
| rustviz-lib/tests/delivery/short_circuit.rs | Require all six examples from two_checks on the public page. |

## Inside a list input

| Shared file | Reason |
| --- | --- |
| audit/choices.rs | Read written descendants of generated expressions while looking for a refusal. |
| audit/contract/basis.rs, basis/chains.rs and basis/coverage.rs | Remove partial end dates per keeper. Retain the whole component of an issue and check descendant demands. |
| audit/contract/loans.rs and statements.rs | Date the line from the component's last demand. |
| audit/contract/references.rs and references/claims.rs | Date the result on the input and the transfer from the same reconstructed restriction end. |
| audit/tests.rs and rustviz-lib/tests/delivery/short_circuit.rs | Check the two files, their neighbours and changed words or links. |
| rustviz-lib/tests/common/page/loans.rs and loans/edits.rs | Check the original later use after a linked conflict when the inserted line closes a lifetime gap. |

## Borrowing a selected element for a method

| Shared file | Reason |
| --- | --- |
| lowered.rs and lowered/borrowing.rs | Track the result of a checked index operation as the start of a fresh shared address for a method. |
| audit/tests/list_inputs.rs and rustviz-lib/tests/delivery/short_circuit.rs | Reject a claim of a copy in place of a borrow. Exercise the public result on six functions. |

## A tag read before the branch

| Shared files | Reason |
| --- | --- |
| history and answer | Identify an inspection of a returned enum and the loan it can hold. |
| values and values/enclosed | Consume the anonymous value at the tag read. |
| replay/control, replay/loans and replay/loans/enclosed | Place a named or anonymous read at the discriminant assignment, verify the destination and use, and find the actual loan end. |
| page/describe and page/branch/after | Use the existing end dot and locate corresponding reads across visits. |
| audit/contract, audit/contract/basis/blocks/arms, blocks/order and subjects | Demand the exact call, read and branch in order. |
| audit/contract/basis/chains, conflicts and positions | Include the lifetime requirement of the returned place. The read of a private result cannot change a name. |
| audit/contract/loans, references, references/claims/ends and statements/suppliers | Recover the release, date, link and absence of a named holder at an editable cut. |
| audit/witnesses/holders and holders/lifetimes | Check the source line and both adjacent MIR instructions. |
| audit/marks/branch/family, family/remaining and family/support | Include losses on all installed values that carry loans. Distinguish release after the tag from release on return. |
| steps/tested | Require the anonymous inspection between the call and dispatch, keeping the original tests on both destruction orders. |
| audit/tests/list_inputs and rustviz-lib/tests/delivery/short_circuit | Shift the tag date in an otherwise unchanged proof. Read the public examples and test their proposed edits. |

## References copied out of lists

Paths below start in rustviz-plugin/src/steps and end in .rs
unless another directory is given. The argument, including
the extra outlives constraint on the private return, is in
[84-reference-elements](84-reference-elements.md).

* written and written/indexing recognize the type inside a
  private lookup address. lowered, lowered/indexing and
  lowered/transfers check its only permitted use and its
  actual element type. replay/mod selects this private type
  reader only at the lookup. replay/elements matches the
  particular assignment.
* history distinguishes an address from the value it supplied.
  values/carriers and values/choices keep the borrow against
  the list until the use of that address. values/enclosed
  follows lifetime positions exposed by a copy.
* replay/loans, replay/loans/pointers and replay/loans/relations
  recover the projected source, the required assignment edge,
  and the set of loans in each position from rustc.
* audit/elements checks both types and both ends of the
  transfer. audit/witnesses, audit/witnesses/holders and
  audit/witnesses/holders/lifetimes recover the suppliers and
  uses in the instruction evidence. In audit/contract, basis
  and basis/{chains,conflicts,contents,coverage,family,positions}
  check the corresponding claims independently, walking from
  each use back to earlier positions.
* words, page/describe and page/describe/elements name a copy
  and the owners still needed by it. audit/speech reads these
  sentences. audit/contract/{loans,loans/conflicts,loans/lifetime,
  statements/suppliers} check them against current owners,
  blocked uses and actual suppliers. page/project and
  audit/contract/excerpt keep the lookup with its receiving name.
* The lesson tests in rustviz-plugin/steps/short_circuit and
  the page changes in audit/tests/short_circuit exercise each
  responsibility. rustviz-lib/tests/delivery/short_circuit adds
  the examples. rustviz-lib/tests/common/page/loans and its
  new elements module follow a reference back to the visible
  copy arrow, incoming list, brackets and destination.

The two-shelf example also changes when the calculations in
values/choices and audit/contract/basis have all their inputs.
values/enclosed shares each binding's positions. The check in
audit/contract/basis/positions collects the paths between
bindings before it answers any question about a loan.
words/across and audit/speech/across give and check a shorter
sentence when *all* the alternatives are copied references.
rustviz-lib/tests/common/page also follows the incoming
references stored through a mutable list. Its loans module
requires every set of brackets named in the joined line.

For the [written type](84-sharing-an-address.md), lowered/indexing
now identifies the private read in one place. lowered and
lowered/transfers require the right shape and type. replay/mod
consumes the address, replay/loans/pointers records the use and
replay/loans/relations starts the inner propagation there.
replay/loans checks both edges with the common reborrow test,
including an instruction change for each. The public reader
runs 84/annotated_title through rustviz-lib/tests/delivery/short_circuit.

## A list on one way

[The argument](84-lists-on-one-way.md) uses the existing payments
and the shared lifetime positions. Remove the snapshot restriction
from written/branches and its call in written/boolean. The HIR
check in replay/outline dates the inspection of a product at the
same closing brace as a reference. replay/loans/enclosed records
the last possible later use of an incoming definition even when
its first local loan comes later. The source evaluator and
independent reader already ask this question about the definition.

Replace the exclusion in steps/lists with checks of the exact
visits of the two ends. audit/tests/short_circuit changes both
halves together. rustviz-lib/tests/delivery/short_circuit checks
the four programs of lists on the installed page with the pin.

At a break, audit/contract/basis and its permissions module
use the recorded exits to distinguish a future lender from
an expired one. A private delivery shares the lifetime positions
of its choice in values/enclosed. In audit/contract/basis the
inverse calculation in positions, the dates in chains, coverage
and intervals, and the compiler witnesses in audit/witnesses/holders
trace the same supply independently. lowered shares the operand
type comparison with replay/outline. replay/control and page/describe
link a saved result back to its arm when another argument has a
break. rustviz-lib/tests/common/page and page/loans follow the
links of a result delivered to a mutable receiver, including a
receiver used through a named mutable reference.

## Shared with steps/71-joined

These 196 files already existed at a63b46805. Each differs
in this branch. Source paths below are relative to
`rustviz-plugin/src/steps/` unless they start with a crate name
or `README`. Earlier sections trace the successive integrations.
For the rules at this join see [the argument](84-meeting-71.md).
The obsolete file `audit/choices/reassign.rs` is removed.

| Files | Why |
| --- | --- |
| `arithmetic.rs`, `roles.rs`, `roles/rules.rs`, `whole.rs`, `written.rs`, `written/application.rs`, `written/borrowing.rs`, `written/branches.rs`, `written/construction.rs`, `written/format.rs`, `written/indexing.rs`, `written/interface.rs`, `written/vector.rs` | Read each operation in its expression position, with the type and rules for the written operands, arguments, addresses and lists. |
| `answer.rs`, `history.rs`, `paths.rs`, `values.rs`, `values/carriers.rs`, `values/choices.rs` | Retain the value and address at each switch. Follow actual inputs, contained lifetimes, saved operands and their separate ends on later assignments. |
| `lowered.rs`, `lowered/aggregate.rs`, `lowered/borrowing.rs`, `lowered/flow.rs`, `lowered/flow/cases.rs`, `lowered/flow/conditions.rs`, `lowered/indexing.rs`, `lowered/interface.rs`, `lowered/invocation.rs`, `lowered/transfers.rs`, `lowered/types.rs` | Identify control edges and storage in unoptimised MIR. Keep compiler identities for typed operations, conversions and subscript calls. |
| `replay/loans.rs`, `replay/loans/activation.rs`, `replay/loans/calls.rs`, `replay/loans/conflicts.rs`, `replay/loans/contents.rs`, `replay/loans/departures.rs`, `replay/loans/format.rs`, `replay/loans/instance.rs`, `replay/loans/invalidations.rs`, `replay/loans/pointers.rs`, `replay/loans/relations.rs`, `replay/loans/storage.rs` | Verify issued addresses, typed positions, moves, reservations and deaths against MIR loans and liveness on each visit. |
| `replay/construction.rs`, `replay/control.rs`, `replay/mod.rs`, `replay/outline.rs`, `replay/places.rs`, `replay/questions.rs`, `replay/runtime.rs`, `replay/tests.rs` | Compare each delivery, branch, supplier and editable source position to the corresponding operation on an actual compiler walk. |
| `barriers.rs`, `barriers/expressions.rs`, `barriers/holders.rs`, `expansion.rs`, `formatting.rs`, `formatting/instructions.rs`, `vectors.rs`, `vectors/instructions.rs` | Recognise formatted values, comparisons and lists at their written inputs. Charge compiler-generated reads and writes to the enclosing expansion. |
| `page/branch.rs`, `page/branch/table.rs`, `page/branch/table/consequences.rs`, `page/branch/table/delivery.rs`, `page/branch/table/gaps.rs`, `page/branch/table/labels.rs`, `page/branch/table/marks.rs`, `page/branch/table/packing.rs`, `page/branch/table/paint.rs`, `page/branch/table/paint/collect.rs`, `page/branch/table/payments.rs`, `page/branch/table/position.rs`, `page/branch/table/questions.rs`, `page/branch/table/stops.rs`, `page/branch/table/storage.rs`, `page/branch/table/tests/projection.rs`, `page/branch/table/view.rs` | Schedule the two alternatives in the ordinary table. Keep congruent transfers together and preserve activation dates, right-side signs and individual ends. |
| `page/describe.rs`, `page/describe/construction.rs`, `page/describe/indirect.rs`, `page/describe/loss.rs`, `page/describe/results.rs`, `page/describe/stretches.rs`, `page/layout.rs`, `page/layout/flow.rs`, `page/model.rs`, `page/project.rs`, `page/svg/code.rs`, `page/svg/mod.rs`, `words.rs`, `words/across.rs` | Place the signs, links and visible dates for a saved value, temporary or element. Distinguish skipping, copying, borrowing and releasing in the captions. |
| `audit/tests.rs`, `audit/tests/answers.rs`, `audit/tests/answers/returned.rs`, `audit/tests/paths.rs`, `audit/tests/positions.rs` | Exercise mutations of the links, statements and histories and check the old examples at the extended boundary. |
| `audit/contract/basis.rs`, `audit/contract/basis/blocks.rs`, `audit/contract/basis/blocks/arms.rs`, `audit/contract/basis/blocks/calls.rs`, `audit/contract/basis/blocks/order.rs`, `audit/contract/basis/chains.rs`, `audit/contract/basis/conflicts.rs`, `audit/contract/basis/contents.rs`, `audit/contract/basis/coverage.rs`, `audit/contract/basis/declarations.rs`, `audit/contract/basis/family.rs`, `audit/contract/basis/permissions.rs` | Reconstruct suppliers, loans, typed storage and arm positions independently. Derive all payments from these and their coverage on the actual visits. |
| `audit/contract.rs`, `audit/contract/arms.rs`, `audit/contract/conclusion.rs`, `audit/contract/construction.rs`, `audit/contract/excerpt.rs`, `audit/contract/literals.rs`, `audit/contract/loans.rs`, `audit/contract/loans/conflicts.rs`, `audit/contract/loans/order.rs`, `audit/contract/loans/storage.rs`, `audit/contract/references.rs`, `audit/contract/references/claims.rs`, `audit/contract/references/claims/basic.rs`, `audit/contract/references/claims/ends.rs`, `audit/contract/references/claims/places.rs`, `audit/contract/results.rs`, `audit/contract/statements.rs`, `audit/contract/statements/suppliers.rs`, `audit/contract/subjects.rs` | Require every transfer, receipt, end, condition and claim at an editable position, with the right date and links. |
| `audit/captions.rs`, `audit/code.rs`, `audit/marks.rs`, `audit/marks/branch.rs`, `audit/marks/branch/family.rs`, `audit/marks/branch/family/gaps.rs`, `audit/marks/branch/family/payments.rs`, `audit/marks/branch/family/storage.rs`, `audit/marks/branch/lane.rs`, `audit/marks/stretches.rs`, `audit/speech.rs`, `audit/speech/across.rs`, `audit/tracks.rs` | Recover columns, visits, claims, speech and geometry from public marks. Test the support for each reason, including marks on just one leg. |
| `audit/application.rs`, `audit/barriers.rs`, `audit/barriers/expressions.rs`, `audit/barriers/holders.rs`, `audit/choices.rs`, `audit/choices/reassign.rs`, `audit/listing.rs`, `audit/listing/cost.rs`, `audit/listing/fields.rs`, `audit/listing/routes.rs`, `audit/mod.rs`, `audit/occurrences.rs`, `audit/roles.rs`, `audit/witnesses.rs`, `audit/witnesses/dates.rs`, `audit/witnesses/holders.rs`, `audit/witnesses/holders/lifetimes.rs` | Admit only the verified language and its typed operations. Check refusals at their source, even inside a macro. Retire the assignment refusal where the old operand survives separately. |
| `file.rs` | Use both ends of each written occurrence in the source and instruction maps. |
| `mod.rs` | Connect the independent analyses and their tests. |
| `rustviz-lib/tests/common/page.rs`, `rustviz-lib/tests/common/page/dates.rs`, `rustviz-lib/tests/common/page/loans.rs`, `rustviz-lib/tests/common/page/loans/edits.rs`, `rustviz-lib/tests/common/page/loans/edits/alternatives.rs`, `rustviz-lib/tests/common/page/loans/edits/demand.rs`, `rustviz-lib/tests/common/page/loans/extension.rs`, `rustviz-lib/tests/common/page/loans/paired.rs`, `rustviz-lib/tests/common/page/positions.rs` | Read the public panels, map every action back to source and check the permissions and cited conflicts by inserting statements. |
| `rustviz-lib/tests/book.rs`, `rustviz-lib/tests/borrow.rs`, `rustviz-lib/tests/corpus.rs`, `rustviz-lib/tests/delivery.rs`, `rustviz-lib/tests/rv3_issues.rs` | Keep the installed examples and the expected counts up to date, including the book and the older regressions. |
| `rustviz-lib/src/key/key.html` | Explain the first and second legs of the fork using the same terms as on the page. |
| `rustviz-lib/src/lib.rs` | Recognise let-chain notices and preserve the older wire vocabulary. |
| `rustviz-plugin/steps/branches.rs`, `rustviz-plugin/steps/check.rs`, `rustviz-plugin/steps/conditions.rs`, `rustviz-plugin/steps/exclusive.rs`, `rustviz-plugin/steps/page.rs`, `rustviz-plugin/steps/page/answers.rs`, `rustviz-plugin/steps/page/key.rs`, `rustviz-plugin/steps/page/notices.rs`, `rustviz-plugin/steps/page/receipts.rs`, `rustviz-plugin/steps/receivers.rs`, `rustviz-plugin/steps/show.py`, `rustviz-plugin/steps/temporary.rs`, `rustviz-plugin/steps/tested.rs`, `rustviz-plugin/steps/vectors.rs`, `rustviz-plugin/steps/wholes.rs` | Include the lessons in the driver and check coverage, release words and the dates and masks on published marks. |
| `README.md`, `rustviz-plugin/README.md`, `rustviz-plugin/docs/element-ids.md`, `rustviz-plugin/steps/12-formatting.md`, `rustviz-plugin/steps/15-printing.md`, `rustviz-plugin/steps/19-answers.md`, `rustviz-plugin/steps/75-roles.md`, `rustviz-plugin/tests/book/README.md` | Describe the admitted cases and the meanings of the affected signs and notices. |

## Shared with steps/118-branches

These 211 files already existed at d3e2f4c71. Each differs
in this branch. Source paths below are relative to
`rustviz-plugin/src/steps/` unless they start with a crate name
or `README`. Earlier sections trace the successive integrations.
For the rules at this join see [the argument](84-meeting-118.md).
The obsolete file `audit/choices/reassign.rs` is removed.

| Files | Why |
| --- | --- |
| `arithmetic.rs`, `roles.rs`, `roles/rules.rs`, `whole.rs`, `written.rs`, `written/application.rs`, `written/borrowing.rs`, `written/branches.rs`, `written/construction.rs`, `written/format.rs`, `written/indexing.rs`, `written/interface.rs`, `written/vector.rs` | Read each operation in its expression position, with the type and rules for the written operands, arguments, addresses and lists. |
| `answer.rs`, `history.rs`, `paths.rs`, `values.rs`, `values/carriers.rs`, `values/choices.rs`, `values/choices/edits.rs` | Retain the value and address at each switch. Follow actual inputs, contained lifetimes, saved operands and their separate ends on later assignments. |
| `lowered.rs`, `lowered/aggregate.rs`, `lowered/borrowing.rs`, `lowered/flow.rs`, `lowered/flow/cases.rs`, `lowered/flow/conditions.rs`, `lowered/indexing.rs`, `lowered/interface.rs`, `lowered/invocation.rs`, `lowered/transfers.rs`, `lowered/types.rs` | Identify control edges and storage in unoptimised MIR. Keep compiler identities for typed operations, conversions and subscript calls. |
| `replay/loans.rs`, `replay/loans/activation.rs`, `replay/loans/calls.rs`, `replay/loans/conflicts.rs`, `replay/loans/contents.rs`, `replay/loans/departures.rs`, `replay/loans/edits.rs`, `replay/loans/format.rs`, `replay/loans/instance.rs`, `replay/loans/invalidations.rs`, `replay/loans/pointers.rs`, `replay/loans/relations.rs`, `replay/loans/storage.rs` | Verify issued addresses, typed positions, moves, reservations and deaths against MIR loans and liveness on each visit. |
| `replay/construction.rs`, `replay/control.rs`, `replay/mod.rs`, `replay/outline.rs`, `replay/places.rs`, `replay/questions.rs`, `replay/runtime.rs`, `replay/tests.rs` | Compare each delivery, branch, supplier and editable source position to the corresponding operation on an actual compiler walk. |
| `barriers.rs`, `barriers/expressions.rs`, `barriers/holders.rs`, `expansion.rs`, `formatting.rs`, `formatting/instructions.rs`, `vectors.rs`, `vectors/instructions.rs` | Recognise formatted values, comparisons and lists at their written inputs. Charge compiler-generated reads and writes to the enclosing expansion. |
| `page/branch.rs`, `page/branch/order.rs`, `page/branch/table.rs`, `page/branch/table/consequences.rs`, `page/branch/table/delivery.rs`, `page/branch/table/gaps.rs`, `page/branch/table/labels.rs`, `page/branch/table/marks.rs`, `page/branch/table/packing.rs`, `page/branch/table/paint.rs`, `page/branch/table/paint/collect.rs`, `page/branch/table/paint/release.rs`, `page/branch/table/payments.rs`, `page/branch/table/position.rs`, `page/branch/table/questions.rs`, `page/branch/table/schedule.rs`, `page/branch/table/stops.rs`, `page/branch/table/storage.rs`, `page/branch/table/tests.rs`, `page/branch/table/tests/comparison.rs`, `page/branch/table/tests/projection.rs`, `page/branch/table/view.rs` | Schedule the two alternatives in the ordinary table. Keep congruent transfers together and preserve activation dates, right-side signs and individual ends. |
| `page/describe.rs`, `page/describe/construction.rs`, `page/describe/indirect.rs`, `page/describe/loss.rs`, `page/describe/results.rs`, `page/describe/stretches.rs`, `page/layout.rs`, `page/layout/flow.rs`, `page/model.rs`, `page/project.rs`, `page/svg/code.rs`, `page/svg/mod.rs`, `words.rs`, `words/across.rs` | Place the signs, links and visible dates for a saved value, temporary or element. Distinguish skipping, copying, borrowing and releasing in the captions. |
| `audit/tests.rs`, `audit/tests/answers.rs`, `audit/tests/answers/returned.rs`, `audit/tests/paths.rs`, `audit/tests/positions.rs` | Exercise mutations of the links, statements and histories and check the old examples at the extended boundary. |
| `audit/contract/basis.rs`, `audit/contract/basis/blocks.rs`, `audit/contract/basis/blocks/arms.rs`, `audit/contract/basis/blocks/calls.rs`, `audit/contract/basis/blocks/order.rs`, `audit/contract/basis/chains.rs`, `audit/contract/basis/conflicts.rs`, `audit/contract/basis/contents.rs`, `audit/contract/basis/coverage.rs`, `audit/contract/basis/declarations.rs`, `audit/contract/basis/edits.rs`, `audit/contract/basis/family.rs`, `audit/contract/basis/permissions.rs` | Reconstruct suppliers, loans, typed storage and arm positions independently. Derive all payments from these and their coverage on the actual visits. |
| `audit/contract.rs`, `audit/contract/arms.rs`, `audit/contract/conclusion.rs`, `audit/contract/construction.rs`, `audit/contract/excerpt.rs`, `audit/contract/indirect.rs`, `audit/contract/literals.rs`, `audit/contract/loans.rs`, `audit/contract/loans/conflicts.rs`, `audit/contract/loans/order.rs`, `audit/contract/loans/storage.rs`, `audit/contract/references.rs`, `audit/contract/references/claims.rs`, `audit/contract/references/claims/basic.rs`, `audit/contract/references/claims/ends.rs`, `audit/contract/references/claims/places.rs`, `audit/contract/results.rs`, `audit/contract/statements.rs`, `audit/contract/statements/suppliers.rs`, `audit/contract/subjects.rs` | Require every transfer, receipt, end, condition and claim at an editable position, with the right date and links. |
| `audit/captions.rs`, `audit/code.rs`, `audit/marks.rs`, `audit/marks/branch.rs`, `audit/marks/branch/family.rs`, `audit/marks/branch/family/gaps.rs`, `audit/marks/branch/family/payments.rs`, `audit/marks/branch/family/storage.rs`, `audit/marks/branch/lane.rs`, `audit/marks/stretches.rs`, `audit/speech.rs`, `audit/speech/across.rs`, `audit/tracks.rs` | Recover columns, visits, claims, speech and geometry from public marks. Test the support for each reason, including marks on just one leg. |
| `audit/application.rs`, `audit/barriers.rs`, `audit/barriers/expressions.rs`, `audit/barriers/holders.rs`, `audit/choices.rs`, `audit/choices/reassign.rs`, `audit/listing.rs`, `audit/listing/cost.rs`, `audit/listing/fields.rs`, `audit/listing/names.rs`, `audit/listing/routes.rs`, `audit/mod.rs`, `audit/occurrences.rs`, `audit/roles.rs`, `audit/witnesses.rs`, `audit/witnesses/dates.rs`, `audit/witnesses/holders.rs`, `audit/witnesses/holders/lifetimes.rs` | Admit only the verified language and its typed operations. Check refusals at their source, even inside a macro. Retire the assignment refusal where the old operand survives separately. |
| `file.rs` | Use both ends of each written occurrence in the source and instruction maps. |
| `mod.rs` | Connect the independent analyses and their tests. |
| `rustviz-lib/tests/common/page.rs`, `rustviz-lib/tests/common/page/dates.rs`, `rustviz-lib/tests/common/page/loans.rs`, `rustviz-lib/tests/common/page/loans/edits.rs`, `rustviz-lib/tests/common/page/loans/edits/alternatives.rs`, `rustviz-lib/tests/common/page/loans/edits/demand.rs`, `rustviz-lib/tests/common/page/loans/extension.rs`, `rustviz-lib/tests/common/page/loans/paired.rs`, `rustviz-lib/tests/common/page/positions.rs`, `rustviz-lib/tests/common/page/releases.rs` | Read the public panels, map every action back to source and check the permissions and cited conflicts by inserting statements. |
| `rustviz-lib/tests/book.rs`, `rustviz-lib/tests/borrow.rs`, `rustviz-lib/tests/corpus.rs`, `rustviz-lib/tests/delivery.rs`, `rustviz-lib/tests/rv3_issues.rs` | Keep the installed examples and the expected counts up to date, including the book and the older regressions. |
| `rustviz-lib/src/key/key.html` | Explain the two legs, the call-start sign and why a returned borrow can have no local end arrow. |
| `rustviz-lib/src/lib.rs` | Recognise let-chain notices and preserve the older wire vocabulary. |
| `rustviz-plugin/steps/branches.rs`, `rustviz-plugin/steps/check.rs`, `rustviz-plugin/steps/coercions.rs`, `rustviz-plugin/steps/conditions.rs`, `rustviz-plugin/steps/exclusive.rs`, `rustviz-plugin/steps/installations.rs`, `rustviz-plugin/steps/joined.rs`, `rustviz-plugin/steps/page.rs`, `rustviz-plugin/steps/page/answers.rs`, `rustviz-plugin/steps/page/key.rs`, `rustviz-plugin/steps/page/notices.rs`, `rustviz-plugin/steps/receivers.rs`, `rustviz-plugin/steps/show.py`, `rustviz-plugin/steps/slices.rs`, `rustviz-plugin/steps/temporary.rs`, `rustviz-plugin/steps/tested.rs`, `rustviz-plugin/steps/vectors.rs`, `rustviz-plugin/steps/views.rs`, `rustviz-plugin/steps/wholes.rs` | Include the lessons in the driver and check coverage, release words and the dates and masks on published marks. |
| `README.md`, `rustviz-plugin/README.md`, `rustviz-plugin/docs/element-ids.md`, `rustviz-plugin/steps/12-formatting.md`, `rustviz-plugin/steps/15-printing.md`, `rustviz-plugin/steps/19-answers.md`, `rustviz-plugin/steps/75-roles.md`, `rustviz-plugin/tests/book/README.md` | Describe the admitted cases and the meanings of the affected signs and notices. |
