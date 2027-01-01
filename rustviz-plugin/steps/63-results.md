# Where does the borrow of a returned reference end?

In [optional_print](63/optional_print.rs), follow the arrow from
`s` to `first`. Using `t` keeps `s` borrowed. The borrow is still active at the
test on line 9 because the print is reachable. Take the
way without the print. The borrow ends as soon as that way starts.
Take the other way and it ends at the print. On line 12 either
way allows the move of `s`.

## One installation can require several inputs

**The signature decides which operands contribute.** Use the
[position check](56-answers.md) at each application. A literal adds
no read. A read of a parameter contributes even when it carries
no local loan. An unnamed result contributes the leaves of its own
required inputs. Induction in evaluation order gives exactly the
read and borrow occurrences at the leaves. Two reads can require
the same loan. Some results require no local loan. In [fixed_caption](63/fixed_caption.rs)
the move before the test is legal even though the arm uses the result.

**A name still has its one source on every path reaching a use.**
A result with one installation can arrive before, after or inside
a choice. A [mutable result](54-mutable.md) still needs the single
fresh input, including any private reborrows in its delivery.
Keep the [transfer rule](66-edges.md). To follow a contributing
read back to a named predecessor, that
predecessor must already be installed on this path. To follow a
borrow, start at its issue and include the loans on the way to its
base. Thus the obligations of the one installation already include
all the issues entering it by transfer, by induction on the order
of installations. A decision in an operand still obeys the rules
for [arguments](36-with-19.md). The separate two-source case
of [28](28-fresh.md) does not gain a second consumer.

## The checks at a decision

**The compiler must account for the same inputs.** At a call,
[check the instantiated regions](../src/steps/replay/loans/calls.rs)
and the contributing positions. Add an edge from each corresponding
operand local to the destination in the
[compiler-local graph](../src/steps/replay/loans/relations.rs).
Include implicit slice conversions. Compare reachability from the
issued loans with reachability in the complete outlives graph.
The [outgoing mutable reference](54-mutable.md) retains the separate
check of all reborrows against the promised lifetime at the return.

**An end at entry requires a use on another continuation.** In
[one_heading](63/one_heading.rs), follow both inputs of `title`.
On the middle arm each end links to the reads on lines 10 and 12.
The [source walk](../src/steps/values/choices.rs) groups visits by
the choices made before this test. It charges each later use of an
incoming receipt to every required issue. The compiler checks the
last use or departure on its own path. The
[page check](../src/steps/audit/contract/basis/family.rs) recovers
the uses of the actual receipt and dates an entry only where no
later demand for that issue wins.

**The input arrow cannot promise a last line from one arm.** It
links to the first intervening test if the borrow reaches one,
and to the last use otherwise. The [independent check](../src/steps/audit/contract/references/claims.rs)
starts at the operand, works back from the uses of the result and
requires the corresponding link and date. Each end still belongs
to its own paths.

**A use after the join requires every owner on every way.**
In [after_change](63/after_change.rs), try copying `text` before
line 15. Rust points at the mutable borrow on line 11 and the
assignment on line 13. The joined line links each declaration,
issue and conflict together. The [conclusion](../src/steps/audit/contract/conclusion.rs)
checks each possible cause against the arriving explanations.
The same signature must justify the complete list of owners.

**A read can have different consequences on the two ways.** In
`bonus`, the test can lead to a write through the result of
`counter`. The update of `score` on line 27 then prevents a further
use of `p`. On the other way it is the read on line 29 that prevents
it. The [read](66-reads.md) itself occurs on both ways. In `pass`, the move into
`q` makes `p` unavailable even before a conflict with the original
borrow. A later write through `p` needs both a value and a usable
loan.

## Boundary

The last function in optional_print gets its reference from
different calls in the two arms. Its notice points to the first
such call. A common recipient with alternative installations needs
a further argument about the effects of an added use on other
arms. The [tests](page/results_at_choices.rs) distinguish this
boundary from a single call whose result is used on just one way.
