# Which inputs does this result still need?

In [two_positions](56/two_positions.rs) put the cursor on the
arrow to `text`. The links include both `name` and `(name)`.
Inside the last argument, the call is waiting for **two** saved
copies. Using its result requires **one** loan of `card`.

Keep the admitted functions of [55](55-index.md) and
[53](53-sites.md), with the limits of each rule per function.
Use the [premises of 19](19-answers.md) on each
[visit of 43](43-contract.md). In particular the reader knows
the typed expressions, operations and operands, display rows
and source positions. It also needs the **declared** lifetime
relation of each resolved callee. It derives the
contributing positions, loan ancestry, holders, dates and
permissions from those premises. The proposed answers must agree.

## A · Which positions count?

**The declaration belongs to this call.** The [page reader](../src/steps/audit/contract/basis/declarations.rs)
looks up the definition of the typed function or method, including
the receiver at position zero. For a local definition it reads
the compiler signature and predicates, including inherited
parameters. Index early and bound lifetimes by declaration.
Compare the entire diagram with the saved interface. The library
rules require the resolved operations for taking a String slice,
trimming and [indexing](55-index.md). A local function named
`as_str` can return a literal. A [field address](41-fields.md)
inside a getter needs the resolved field index and receiver too.

**An extra use reaches exactly the selected inputs.** Draw an
edge from the longer lifetime to the shorter for each declared
bound. Starting at the result, add predecessors until stable.
After each pass the set contains all vertices within one more
edge, and every addition has a path to the result. The diagram
is finite. Remove the analogous closure from `'static`, since
those constraints apply even if the result is discarded. Take
every input at a remaining vertex, in order. With no reference
result the list is empty. This uses the [signature rule](31-bounds.md)
for this class of types. The [instruction check](../src/steps/replay/loans/calls.rs)
still requires the actual lifetime connections at each application.

**Two equal arguments still have separate occurrences.** The
[application check](../src/steps/audit/contract/basis/blocks/calls.rs)
requires the selections in the interface and the expression, then
the position and full operand extent of each requirement on the
operation. The compiler's adjustment determines which producers
supply a slice. In `label`, the bound `'b: 'a` brings in the first input.
The second has the result lifetime itself. Removing either position
would leave the set of loans unchanged.

## B and C · Which loan ends when?

**A copy preserves the supplier.** In [two_sources](56/two_sources.rs),
`line` gets the result of `title`. That function returns its first
argument, yet both `day` and `month` must stay borrowed through
line 12. In [evaluation order](../src/steps/audit/contract/basis/chains.rs),
each installation and call can depend only on earlier producers.
Start a loan at a borrow. A literal and an incoming reference
contribute no local loan. Take the union of the immediate loans
of the selected operands at a call. Keep the call itself as the
supplier, even for an empty union. Following each loan through
its parents now gives all the obligations of a use.

**A waiting operand lasts through the call.** Keep every argument
edge until completion, including unselected operands. A formatting
address also keeps the value being printed. Add each named holder
from installation through its last use, including inspection and
the [dispatch rule](43-contract.md) when applicable. Charge the
copy out of an indexed element to its anonymous reference. Each
interval charges every required ancestor. At a break include an interval
if its producer has run and its last demand is still ahead. The latest endpoint gives
the end for each issue, taking the last contributing operand on
a tie at a call. Retirement cuts the restriction on that pointer
alone. A reborrow delivered to the caller has no local end.

**A holder and its parent can have different dates.** In
[next_count](56/next_count.rs) the loan through `current` ends
on line 10. The loan of `total` lasts through line 11. Check
the dates a second way. In reverse order every user has already
been seen. Pass the latest requirement back across a delivery
or copy, and from a call result to just its selected positions.
A child can extend the parent's date. A later use of the parent
leaves the child's date alone. The [object table](../src/steps/audit/contract/basis/contents.rs)
also distinguishes a write through `next` from the unknown
contents of `total` after the call. The signature establishes
no equality between those places.

**The earliest obstacle can belong to the second input.** In
[old_label](56/old_label.rs), `date` changes before `name`.
The [reverse scan](../src/steps/audit/contract/basis/conflicts.rs)
keeps the next obstruction to shared and exclusive use at each
place. At an issue, query the suffix before adding that issue's
own access. A reservation can obstruct an exclusive loan before
activation obstructs a shared one. For each surviving receipt
take every required link, keeping its first loss before the
receipt closes. Compare by execution order, including inner
braces before outer ones. Line 9 explains the stroke. The later
loss on line 10 remains a separate obligation.

## D, E and F · What must the reader check?

[Compare every answer](../src/steps/audit/contract/basis.rs) with
the agreed history before accepting the marks. This includes the
waiting copies, the order of ends, the first loss on each loan
and the [permissions](../src/steps/audit/contract/basis/permissions.rs)
at every cut. Retain the [rule for a common line](51-answers.md)
and the [one-statement interpretation](19-key.md).

| Words on a line | Independent question at this break |
|---|---|
| “holds the mutable reference returned by” | Does the current installation lead to this result, with the right type and no intervening reborrow or slice conversion? |
| “from trim” | Which call supplied this holder? A further call can replace the supplier while preserving the loan. |
| “By slot’s signature” | Is this one exclusive keeper relying on that call for this loan? Which named place does the issue borrow? |
| “ends on” | What is the latest date through any holder required here? |
| “using that value would keep” | Which distinct owners does this receipt require? Does the spelling still allow replacement of this binding? |

The [line check](../src/steps/audit/contract/statements.rs) asks
these questions of the [installations and demands](../src/steps/audit/contract/statements/suppliers.rs)
on each visit. For an arrow, dot or function sign, follow the
written expression out to its consumer, including a return or
discard. The [result check](../src/steps/audit/contract/references/claims.rs)
compares the actual claims with that destination, the complete
input links, the owners and the conversion. A continued argument
needs the date through that operand. The [grammar](../src/steps/audit/speech.rs)
checks the words read from the page.

The [tests](../src/steps/audit/tests/answers/returned.rs) change
both histories or print a grammatical sentence from an altered
claim. The [page tests](page/answers.rs) check links and ask
rustc about single edits. These checks assume the admitted types,
operations and their connection to the program. They neither
reconstruct MIR from the source nor establish the meaning of
arbitrary English. The [limits on mutable results](54-mutable.md)
and the assumption of normal return still apply.
