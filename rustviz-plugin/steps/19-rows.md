# When does the dot belong here?

In [replace](93/replace_a_title.rs) the old page gave `title`
its new String on line 5. It dropped the old one on that line
too. Replace `3` on line 6 with `title.len()`. Rust accepts it.
With `other.len()` it reports E0382. That first argument has
moved, while the old title still belongs to the caller.

The [same distinction](91/borrow_ends_after_the_write.rs)
applies to a write through `r`. The old arrow on line 8 said
“r isn’t used after L10, so this mutable borrow of pages ends
here.” Rust rejects a second mutable borrow on line 9 with
E0499. It accepts one on line 12 of the same statement.

## The operation and its delivery

Give an event its own date once. The words “ends here”, the dot,
the return arrow and a change of state due to that event all
use the date. A link still identifies the token that explains
the event. For a [conflict](19-lines.md), underline the place and
use the event date for the number. In [through](18/store_tracks.rs), those rules yield
line 7 for the place, line 8 for the call, line 9 for the
replacement and the end of the borrow.

| Act | Date |
| --- | --- |
| Read or move from a name | The name |
| Explicit copy through a pointer | End of the operand of the star |
| Call finishing with its inputs | Closing delimiter of its own argument list |
| Calculation | Last token of the last operand |
| Replacement or assignment to a vacant place | Last token of the whole right side |
| Inspection of a new reference | Last token of the initializer |
| End of a restriction | Completion of the [final demand](19-answers.md), limited by storage of the place |
| Discard or scope exit | Terminator or closing brace |

Induct in evaluation order. A move into an argument transfers
the value at the use. A later operand can take place while the
callee still lacks an input. A result has a different event,
at or after the final input. This also handles calls with no
visible arguments. A primitive compound assignment first needs
the complete right side, then the old target, then the write.
A replacing drop belongs to the same receipt as the installation.
A tuple assembled by this instruction consumes the saved inputs
between those two acts. All of these steps have the date of
the write. This proves the claim for nested expressions by
applying the rule again at each consumer.

**A declaration can use its destination directly.** In
`let next = { let spare = String::new(); book };` the move
into `next` precedes destruction of `spare`. It would be wrong
to postpone every receipt until the closing brace. Keep a
direct receipt with its supplier. An anonymous unit result or
a [reference passed across a close](17-reborrows.md) can have a
later installation. Inspection of a new reference can follow
the receipt. The name itself still comes into scope after the
semicolon. Its line stays pale until then.

**One arrow needs one height.** A function sign identifies the
source or destination of a transfer, even if that call also
has another act elsewhere. Similarly a diamond can give the
identity of a constructed value at its delivery. A column has
a state on both sides of the transfer. Require
two dots if the acts have different dates. Also separate a
copy through a pointer when both ends use the same column or
a release intervenes, as in `let b = &a; a = *b;`. Read each
dot with its own event and the two operand links. The old
value, if any, can be destroyed only at the receiving dot.
Continue to use the ordinary loop for a one-row self-move.

A physical row can contain several successive acts. The
[track rule](4-page.md) orders their marks. It does not
supply an insertion position. In particular a probe can
extend the right side of a completed assignment just above
a lone semicolon. The [ink rule](delivery-proof.md) stays
conservative through that item. A formatting macro still
groups its input borrows at completion, with uncertain
intervening stretches faded.

## What checks the date?

The [written evaluation](../src/steps/values.rs) takes the
operand of the assignment. The [instruction walk](../src/steps/replay/outline.rs)
pairs the target with the compiler's destination and recovers
the operand separately. Expansion can give just `vec![]` in
`bag = (vec![])`. The written reading matches the final token
of the assignment to its opening parenthesis. The other reading
looks for grouping between the place and the invocation and
peels pairs around the entire assignment by token depth.

The [page reader](../src/steps/audit/contract/basis/blocks.rs)
matches written places to operands, checks the final byte and
requires the write, update read and inspection dates. It
derives each receipt from the consumer. A [test](../src/steps/audit/tests.rs)
changes both histories. Another moves both release dots, the
shaft, arrowhead and hit area while preserving the right sentence.
Neither agreement is enough.

## Reading the two printed panels

An [installed reader](../../rustviz-lib/tests/common/page/dates.rs)
has only the original file, the public claims and links, and the
two SVGs. Use the following order.

1. Identify each operation **before measuring**. The first link
   gives the input or operation. For a receipt, look up the
   target in the syntax. Two separate dots may cite the very same
   operand and destination. The earlier event supplies the value.
   The final event with that pair delivers it. A shared transfer
   has a single event number. A replacing triangle with its own
   claim links the target directly. Choosing the lowest linked dot
   would let a misplaced write borrow the date of a copy.
2. Read the end of the relevant operand, call, field or block
   from the syntax. A declaration can link just the name. Follow
   its initializer to the supplying tail. A call at a block tail
   can finish before the brace and deliver `()` at that brace.
   When the two dates differ, try `{ let _: () = call(); }` on a
   copy to distinguish that type. This small type check runs
   even without the optional tests of every edit.
3. [Measure](../../rustviz-lib/tests/common/page/positions.rs) the
   dots, signs and shafts. Match the arrowhead and hit area to
   the shaft. Both ends must be present at its height. The same
   function can have several signs. Each accompanies the particular
   transfer there. Unpaired results carry their own event. Every
   measured mark belongs in its source row.
4. The ink and its hit areas partition each column from first to
   last dot. Every dot is a stop. A reference can turn dashed
   when an access on **another** column prevents further use.
   Require that linked occurrence at the very joint. Shadows,
   edits and uncertain stretches can introduce other cuts.
5. Check [numbers](19-lines.md) separately. No sentence chooses
   the height of a mark. A final semicolon may be an extra link
   for a same-row edit.

The [swap test](../../rustviz-lib/tests/delivery.rs) exchanges
whole timelines between correct programs whose closing parentheses
differ by one row. The [argument tests](page/inside.rs) try the
lender, older reference and original owner in the last input and
after the write. The [grouping tests](page/grouping.rs) move the
ends of additional pairs apart.

These tests assume the admitted language and the public identities
and links. The plugin separately owes the existence, ordering,
meaning and exact layout of those events. The argument assumes the
pinned compiler’s spans and the ordinary path reaching the operation.
