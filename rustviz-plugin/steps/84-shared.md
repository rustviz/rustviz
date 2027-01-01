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
