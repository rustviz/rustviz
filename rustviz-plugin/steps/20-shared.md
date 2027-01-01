# Shared files in the list work

For the first column compare the list work before the join
with 19-everyday at 47f777366. The second compares the
integrated tree with 65-brackets at 262cfa72d. That comparison
includes the everyday lessons missing from the fork. Each
column lists modifications to **existing** files of its base.
New modules and examples do not count here. In the second
column bold means the brackets branch also changed that file
since 73eb4779b.

## Under rustviz-plugin/src/steps

| Why | Over 19 | Over 65 |
|---|---|---|
| Identify the written form, calls and adjustments and price the choices | `written.rs`, `written/borrowing.rs`, `written/construction.rs`, `written/format.rs`, `written/vector.rs` | **`written.rs`**, **`written/borrowing.rs`**, `written/branches.rs`, **`written/construction.rs`**, `written/format.rs`, `written/indexing.rs`, `written/interface.rs`, **`written/vector.rs`** |
| Resolve macro expansion, check private array or repeat instructions and account for format arguments | `expansion.rs`, `formatting.rs`, `formatting/instructions.rs`, `vectors.rs`, `vectors/instructions.rs` | `expansion.rs`, **`formatting.rs`**, **`formatting/instructions.rs`**, **`vectors.rs`**, **`vectors/instructions.rs`** |
| Read compiler instructions, types and projections for those same operations | `lowered.rs`, `lowered/aggregate.rs`, `lowered/borrowing.rs`, `lowered/invocation.rs`, `lowered/types.rs` | **`lowered.rs`**, **`lowered/aggregate.rs`**, **`lowered/borrowing.rs`**, `lowered/interface.rs`, `lowered/invocation.rs`, `lowered/types.rs` |
| Admit the new forms and retire obsolete refusal messages | `mod.rs` | `barriers.rs`, `barriers/expressions.rs`, **`mod.rs`** |
| Record each supplier and lifetime and derive permitted edits on each visit | `answer.rs`, `history.rs`, `values.rs`, `values/carriers.rs`, `whole.rs` | **`answer.rs`**, **`history.rs`**, **`values.rs`**, **`values/carriers.rs`**, `values/choices.rs`, `whole.rs` |
| Track the owners, call operands and actual borrow periods through moves and departures | `replay/loans.rs`, `replay/loans/activation.rs`, `replay/loans/calls.rs`, `replay/loans/conflicts.rs`, `replay/loans/format.rs`, `replay/loans/invalidations.rs`, `replay/loans/relations.rs` | **`replay/loans.rs`**, **`replay/loans/activation.rs`**, **`replay/loans/calls.rs`**, **`replay/loans/conflicts.rs`**, `replay/loans/departures.rs`, **`replay/loans/format.rs`**, `replay/loans/instance.rs`, **`replay/loans/invalidations.rs`**, `replay/loans/pointers.rs`, **`replay/loans/relations.rs`** |
| Pay for the same events and instruction order on the compiler path | `replay/construction.rs`, `replay/mod.rs`, `replay/outline.rs`, `replay/places.rs` | **`replay/construction.rs`**, `replay/control.rs`, **`replay/mod.rs`**, **`replay/outline.rs`**, **`replay/places.rs`**, **`replay/tests.rs`** |
| Place each occurrence and its links, combine the arrivals and describe the result | `page/describe.rs`, `page/describe/construction.rs`, `page/layout.rs`, `page/model.rs`, `page/project.rs`, `page/svg/code.rs`, `words.rs` | `page/branch.rs`, **`page/describe.rs`**, **`page/describe/construction.rs`**, `page/describe/loss.rs`, `page/describe/results.rs`, **`page/layout.rs`**, **`page/model.rs`**, **`page/project.rs`**, **`page/svg/code.rs`**, **`words.rs`** |
| Check syntax, choices, costs and the exact terms of notices against the source | `audit/code.rs`, `audit/listing.rs`, `audit/listing/cost.rs`, `audit/listing/fields.rs` | `audit/application.rs`, `audit/barriers.rs`, `audit/barriers/expressions.rs`, `audit/choices.rs`, **`audit/code.rs`**, **`audit/listing.rs`**, **`audit/listing/cost.rs`**, **`audit/listing/fields.rs`**, **`audit/mod.rs`** |
| Recover required consumers, time bounds and permissions before checking any caption | `audit/contract/basis.rs`, `audit/contract/basis/blocks.rs`, `audit/contract/basis/chains.rs`, `audit/contract/basis/conflicts.rs`, `audit/contract/basis/contents.rs`, `audit/contract/basis/permissions.rs` | **`audit/contract/basis.rs`**, **`audit/contract/basis/blocks.rs`**, `audit/contract/basis/blocks/calls.rs`, `audit/contract/basis/blocks/order.rs`, **`audit/contract/basis/chains.rs`**, **`audit/contract/basis/conflicts.rs`**, **`audit/contract/basis/contents.rs`**, `audit/contract/basis/declarations.rs`, `audit/contract/basis/family.rs`, **`audit/contract/basis/permissions.rs`**, `audit/witnesses.rs`, `audit/witnesses/holders.rs` |
| Require the corresponding changes, transfers and reasons | `audit/contract.rs`, `audit/contract/construction.rs`, `audit/contract/literals.rs`, `audit/contract/loans.rs`, `audit/contract/statements.rs` | **`audit/contract.rs`**, `audit/contract/conclusion.rs`, **`audit/contract/construction.rs`**, `audit/contract/literals.rs`, **`audit/contract/loans.rs`**, `audit/contract/loans/conflicts.rs`, `audit/contract/references.rs`, `audit/contract/references/claims.rs`, `audit/contract/references/claims/basic.rs`, `audit/contract/references/claims/ends.rs`, **`audit/contract/statements.rs`**, `audit/contract/statements/suppliers.rs` |
| Check marks, track support and sentence meanings | `audit/marks.rs`, `audit/speech.rs`, `audit/tracks.rs` | **`audit/captions.rs`**, **`audit/marks.rs`**, `audit/marks/branch.rs`, `audit/marks/branch/family.rs`, **`audit/speech.rs`**, **`audit/tracks.rs`** |
| Test damaged evidence and pictures and earlier expectations | `audit/tests.rs`, `audit/tests/answers.rs` | **`audit/tests.rs`**, **`audit/tests/answers.rs`**, `audit/tests/answers/sentences.rs` |

## From the repository root

| Why | Over 19 | Over 65 |
|---|---|---|
| Change the notice inventory on the wire | — | **`rustviz-lib/src/lib.rs`** |
| Check real pages, including examples which previously stopped earlier | `rustviz-lib/tests/delivery.rs` | `rustviz-lib/tests/book.rs`, **`rustviz-lib/tests/borrow.rs`**, **`rustviz-lib/tests/common/page.rs`**, **`rustviz-lib/tests/delivery.rs`** |
| Compare both traces including dropped temporaries and update previous boundaries | `rustviz-plugin/steps/check.rs`, `rustviz-plugin/steps/everyday.rs`, `rustviz-plugin/steps/exclusive.rs`, `rustviz-plugin/steps/methods.rs`, `rustviz-plugin/steps/page.rs`, `rustviz-plugin/steps/vectors.rs`, `rustviz-plugin/steps/wholes.rs` | `rustviz-plugin/steps/branches.rs`, **`rustviz-plugin/steps/check.rs`**, **`rustviz-plugin/steps/exclusive.rs`**, **`rustviz-plugin/steps/page.rs`**, `rustviz-plugin/steps/page/notices.rs`, `rustviz-plugin/steps/receivers.rs`, `rustviz-plugin/steps/temporary.rs`, `rustviz-plugin/steps/vectors.rs`, **`rustviz-plugin/steps/wholes.rs`** |
| Explain the changed lesson boundaries and links | `README.md`, `rustviz-plugin/README.md` | **`README.md`**, **`rustviz-plugin/README.md`**, **`rustviz-plugin/docs/element-ids.md`**, `rustviz-plugin/steps/12-formatting.md`, `rustviz-plugin/steps/15-printing.md`, `rustviz-plugin/steps/19-answers.md`, `rustviz-plugin/tests/book/README.md` |
