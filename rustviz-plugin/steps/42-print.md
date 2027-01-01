# Printing beside a choice

Open [announce](42/read_aloud.rs). Just before the `if`, can
we add `let _ = &mut title;`? The `println!` on line 4 still
needs the name borrowed on 2. Try the same edit just inside
the `else`. The title can already change. At the last print
both ways take a new address.

## Rule

Keep [41](41-heights.md), including [dates at entry](41-dates.md). In the general branch rule of
[36](36-with-19.md), admit the direct standard invocations of
[12](12-formatting.md) with the argument types of
[15](15-printing.md) and [19](19-pointers.md). Give each
one continuation and one lane. They can occur before, within
and after choices. A `format!` can supply an operand, including
an arm result. Keep the other restrictions on the surrounding
expression. In particular at this step discarding an owned
result in a statement still belongs to the straight rule.
The small [two-supplier rule](28-fresh.md) is unchanged.

A literal may have no arguments. Each addressed argument
is a whole name, including a reference. Thus printing the
length on line 13 of [shopping](42/print_a_list.rs) works.
Replacing `length` there by `list.len()` needs an address
of a temporary and is outside. A custom formatter has the
same signature obligation and separate membership decision
as on a straight path. We assume the same pinned compiler and
library, Rust 2024 and normal completion as in 36.

## A · Substitution on a visit

Take an invocation `p`. Its support is the set of leaves whose
chosen arms include its occurrence, with no extra choice for
the expansion. On each such visit substitute the operation list
from 12. A private tuple collects shared addresses in evaluation
order. The constructors can use a field several times. The
sink consumes one package and delivers unit or a fresh String.
Printing a mutable reference takes a shared address of its
**slot**. It leaves the pointer in the slot. None of the
formatter's input regions occur in the delivered type.

This substitution commutes with restricting to a chosen arm.
Its private locals have no other consumers, its instructions
have no ordinary alternative and all its public operands are
names. Hence a test, an edge, an earlier waiting argument or
a surrounding store cannot intervene in the substitution.
Two expansions can deliver to one place. For instance both
`format!` calls of [letters](42/two_letters.rs) supply the
return place. On either visit exactly one supplies a receipt,
and its inputs have ceased to be needed by that sink by delivery.
In `post` the first String waits for the second operand. The
move of `gift` on the second arm does not overlap the borrow
needed to produce that first String. In `renew` the old
`code` is destroyed only after the selected operand is ready.

## B and C · What keeps an address in use?

Let `r` hold a reference installed before the test. A formatting
address of `r` is both a new loan of the slot and a use of
the reference it contains. By the field and lifetime argument
of 12 the second demand lasts through the sink. For an incoming
local origin include this use among the future uses of **this
receipt** over every continuation with this prefix. If there
are no such uses on the chosen continuation, this carrier
ceases to be needed on the edge. An issue ends only after
its last carrier and held argument. See [borrow](42/print_twice.rs).
Skipping the first print ends demand through `r`. It does not
end the original loan. A later continuation can print `copy`.
A copied reference has its own receipt. Even `if false` in
`someday` has the continuation that prints.

There is no statement break inside the private sequence. Before
it apply the usual future-use test, including the demand just
derived. After it every new shared loan made only for the sink
has ended. A pre-existing reservation may cross the entire
sequence, as in `entry` in [print_a_list](42/print_a_list.rs).
A shared access is compatible with the reservation. The new
addresses and the use through `r` end before activation.
[Effects on other arrivals](34-joins.md) and the meet at a
common edit are unchanged. An insertion in the `else` of
`announce` has only arrivals that skip line 4. An insertion
above the test has both continuations. This gives both
directions of the edit test.

## D1 · Which compiler instructions belong to which print?

The [source](../src/steps/written/format.rs) checks the template,
generated bindings, conversions and names. It emits their events
only on entry. Separately, the [instruction reader](../src/steps/formatting/instructions.rs)
works backwards from each resolved sink in a topological order
of ordinary blocks, following actual producers. Charge every
written invocation exactly once against the complete inventory.
In a selected lexical outline require its call exactly when
its written site lies outside every skipped body. The site
of an unbraced macro body is the original invocation in the
student's file. Library source positions cannot establish that
it lies in the arm.

Topological adjacency alone would allow an address on one arm
and its consumer on another. For each block compute the bit set
of normal words visiting it, at most 64 by the independent graph
bound. Require every operation in the package to have the same
nonempty set as the sink. Include **all** private storage starts
and ends. A generated jump out of an unbraced arm must be a
`Goto` from that expansion, immediately after delivery apart
from storage, with the same support. Follow its actual target.
Every ordinary word is a subsequence of the topological order.
Thus it contains either the entire sequence in order or none of
it. In particular each private local lives from its unique start
through all its uses to its unique end on precisely those words.
Public destination storage need not have the same support.
Keep the separate checks on cleanup, including the private owned
result and the public destination.

[Replay](../src/steps/replay/loans/format.rs) demands every
producer, transfer at its actual instruction, reserve and sink
of every reached invocation. Include the record array's private
loan in the visit's accounting and in coverage of the entire
borrow set. Compare the complete sets before and after primary
effects and their unions at joins. The continuation search
through MIR uses the original argument token at a generated
address. Compare the receipts, dates, positions, departed
names and uses, ordinary ends and answers [as in 26](26-ends.md).
The two-supplier exception cannot put a second possible local
origin in a print.

## D2, E and F · Reading it back

Restrict the page to an arriving word. Read the addresses, call
and any separate ends by 12 and the result by 23 and 30. Read
an end on an outgoing edge by 26. These recover the same
public events. A repeated conversion such as `{copy:?}` adds
no second address for the same capture. Two explicit arguments
still give two addresses. Fields, template bytes, private
storage and the array loan have no signs. In particular they
cannot demand a third line for `letters`. Dates of private
address events use the invocation's closing row. A link to the
name that kept a loan alive uses the operand's own span, even
on an earlier row of a multiline invocation.

Conversely every public operand belongs to its invocation on
the support just proved. At a common use one mark suffices on
all arriving visits. Two uses in different arms occupy different
tracks by 41 even when their spelling and their line agree.
The tested temporary in [welcome and waiting](42/print_on_arrival.rs)
keeps its own destruction sites. No part of a print changes
where the enclosing `match` or `if let` ends.

The [compiler tests](printing.rs) try the edits in `announce` and
count conversions' calls, issues and visits in the five examples.
The [private controls](../src/steps/replay/loans/format.rs)
offer each instruction to the sibling sink in `letters` and
erase each record array's witness in turn.

The [three returns](../tests/rv3_issues/1560_three_returns_into_arm_dot.rs)
provide a separate exercise in reading the legs. The written
borrows on lines 3, 4 and 5 all have an end on line 9. Only the
last can reach the third condition. The [library test](../../rustviz-lib/tests/rv3_issues.rs)
takes the 22 previously probed states and the recorded ends on
rows or edges. It compares the names, dates and sets of visits
read back from the release arrows. In particular the two edge
ends at the third condition belong to **both** remaining visits.
