# A view of a fresh title

    let long = ready && String::from(" red ")
        .trim()
        .len()
        > 2;

On the right side, there is one String. It lends to trim.
The result of trim keeps the String borrowed through len.
The comparison can still be running when the borrow has
ended. It has no use for the String. The String drops at the
end of the right side. On the skip there is no String.

## Where to follow the address

Use the input positions required by the result, including
the receiver, as in [84](84-which-input.md). At the end of
the private adjustments the supplying place may be an
unnamed producer. That fact doesn't cut off the path from
a formal to a result. In

    label(hold(&title(), &title()));

both positions of hold can be required by the signature.
Two loans are due even if hold always returns its first input.
Replacing hold with a function whose second input has an
independent lifetime ends the second loan at the inner call.
There is no test on a name like trim or hold.

For a result that carries an address of a fresh whole,
enter the issue in the same loan ledger as the issue of a
named place. It has a receipt, an access, and no earlier
parents. Use the ordinary argument intervals and the ordinary
last demand. Name the place by its production on this walk.
It has no binding, no alternative value and no question at
an insertion point. Use the whole producing range to find its
column across visits. An index on one visit is never an index
into another. A private number has no public column. It still
needs its issue and every edge to its last consumer.

On the instruction side read each location of the anonymous
place. Match its definition, real address, adjustments, actual
argument, instantiated formal and output region. Keep its
loan index through the trail of a returned address. Demand
equality with the compiler sets before and after every
operation, including the terminator of the outer call.
A consumer reached across a choice still needs a saved
operand there. Use the [scope rule](81-temporaries.md) to
verify the later destruction on each arm independently.

## A boundary

    let first = title().trim();

This can compile if first is unused. Adding a later use of
first gives E0716. A call does not extend the lifetime of
the owner to that later use. A declaration like

    let book = &title();

can extend it. A receiver that never survives in a name
needs neither a statement about the later usability of
that name nor a reason for losing it. A name receiving the
view needs both. A transfer whose destination is outside
the verified chain must not borrow the argument for a
shorter chain as evidence. The same applies to a view
inside a container.

## What is owed

Use proposal A in borrowing-a-fresh-title.html. For a visible
owner, pay for the start, the result, the last demand and
the end of storage separately. Keep the original paid end
at a direct call if that call supplies no continuation.
A computed number has no visible destruction. At each
result include each visible contributing owner once.
At each end use the existing release reason and the actual
consumer. At the last character of the destruction scope use
the existing mark for a temporary. A prior, skipped or
neighbouring call cannot pay for that production.

The page check can read the mandatory positions from the
declaration and the call operands from the source. It can
trace those edges backwards from each use, then order the
last needs at every charged location. Independently require
the fresh place at that exact operand, the compiler loan
on that place, the flow of the selected argument through
the result, the complete lifetime and the scheduled drop.
Read back the matching arrows, words, source links and
columns, including their sets of visits. In particular
deleting an edge or shortening both histories at trim
must fail even if the date of the drop still agrees.

## One rule for the cloned String

    z.push_str(title().trim());
    z.push_str(&z.clone());

After the call on the first row its String drops. The second
row owes a **different** column. The old construction for the
[clone](42-temporary.md) numbered a borrowed String by counting
discarded statements. A fresh receiver in the preceding
statement belongs to the count of temporary productions but
never to the count of discarded statements. On this example
that would link the second borrow to the first owner. The page
check refused to publish it.

Read both owners by the ordinary [temporary
rule](81-temporaries.md). Delete the recognition of the pair
of library names and the second walk of the statement list.
Every actual loan of a fresh whole passed to an ordinary call
has a production, issue, argument position and last need. An
immediate shared use can pay the issue and the end on a
single mark. A result can carry the issue into further
operands. In either case the column is identified by the
**production**. The address can have a larger written span,
including an explicit &. Keep that span separately to link
the borrower. A macro can manufacture a private address with
no additional written span.

In particular the check for the old pair must still require
the reservation on z, the read before activation, the real
shared issue of the clone, its conversion and exact second
operand, both ends at the outer call, the retained drop of
the same place at the semicolon and its later storage death.
Read that obligation from the definition and the typed use
of the temporary and from its real drop. No adjacent pair
of terminators, special kind of statement, or counter of
discarded values is needed. The private temporaries created
by formatting and those that have only a number have their
own compiler evidence and need no variable permissions.

The shorter case is the first interval of the longer one.
Use the same issue ledger for both. In particular a call
returning unit cannot forget to pay an input just because
no reference came back. An ordinary result read by address
has no competing name. Its issue key is the preceding receipt
in a private range disjoint from the bindings. Replace that
key by the column of the production before any comparison
of two rows. A generated formatter address belongs to the
package proof, which already consumes it at the sink.

## Returning the loan on the same mark

For a direct argument use [25](25-calls.md). Its closing
payment can be combined with its outward transfer under
the same proof on every visit. All intervening events are
further transfers into this call, with no mutation or
earlier release, closing brace or editable gap. The row
and coverage agree. End the stroke at the final input.
Keep both phases on an unnamed reserved receiver, as in
[20](20-receivers.md). In particular, do not combine the
two arrows on pop even if the argument list is empty.
The released Vec and the Option from pop are separate
transfers.

A named borrowing token has a unique start. In
`title().clone().len()`, the two owners start together.
The identity of the borrowing occurrence on a branch is
the whole address span together with the operation Lend,
also when it pays the end. The two issue records share no
receipt, drop, or consumer. For the later drop use the
interval of the production, even if an earlier & started
on another row. See [the wire description](../docs/element-ids.md).

A generated print package consumes the addresses that it
takes itself. Check those by [20](20-printed-values.md).
An actual call *inside* a printed input still owes its own
loans, independent of that package. It may carry its issue
to the print itself.

The [two examples](84/a_title_for_a_call.rs) two_appends
and another_copy have different numbers of temporaries
on different visits. Only the latter visits that enter the
arm have its clone. Every visit has the final clone. On
the visit which skipped the first two, it still has the
third column on the page.
