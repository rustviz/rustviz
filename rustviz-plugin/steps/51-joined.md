# Which call keeps the borrow?

Follow `view` in [together](51/grouped_calls.rs). The first input
to `pair` ends on 11, the second on 13. The call returns on 14.
The declaration ends on 15. At the next line a copy of `view`
works. Below the move of `a` it fails even though `b` is still
there. Why do the two borrow ends on 14 and the dashes on 16
belong on different rows?

This combines the [pointer](19-pointers.md) and
[choice](36-with-19.md) rules through [39](39-paper.md) with
[shared results](30-results.md) through [50](50-field-slices.md).
Use the following rules where the two meet.

## Which addresses reach the result?

**The declaration determines the required positions at each call.**
Check the lifetime relation [as before](40-witnesses.md), including
the receiver at position zero. Compare the declarations used by
the source and instruction readings, then check their applications
on each ordinary visit. This includes an application in just one
arm. A choice may now carry the references allowed by
[36](36-with-19.md), including `r` in [across](36/separate.rs).
It still cannot choose between two returned references or carry
a call returning a reference through the fork.

**One requirement can reach several loans and several requirements
can reach one loan.** The [source walk](../src/steps/values/carriers.rs)
records the loans of each saved argument. A copy takes its supplier
with it. A call takes the union over the selected positions.
In `together`, `as_str` carries the loan of `a` through `p`.
The second input adds the loan of `b`. Keep both occurrences
even in [pair(p, p)](40/operand_sites.rs). [Replay](../src/steps/replay/loans.rs)
follows the compiler locals, calls and region constraints. The
[page check](../src/steps/audit/witnesses.rs) reads the operands
and their full written spans again. In [title](51/grouped_inputs.rs)
the required input starts at the inner opening parenthesis on 7
and includes its mate on 9.

**The requirements can leave the place unknown.** The
[source reader](../src/steps/written.rs) follows suppliers through
names, copies, reborrows, blocks and slice conversions. Reading
`*r` through a result would need the actual place. A selected
input borrowed through a mutable pointer could prolong its chain
of reborrows past the call. Each case gets a notice. An independent
call elsewhere in the function can still return a reference.
See the [nearby examples](joined.rs).

**A reborrow through a shared address retains its supplier.**
For `fn whole(r: &String) -> &String { &*r }`, the two private
reborrows end in the return place. Under [19](19-pointers.md)
this is the same address as a copy of `r`. The copy arrow can
go to the caller. There is no new public loan of `r`. When a
reborrow chain does lose its use, link the conflicting owner,
the relevant borrow and the change. Only a result can add
links for other required inputs.

## When can the borrow end?

**A holder is needed until its own last use.** A named reference
has its inspection and later uses. A waiting argument lasts to
its call. For each loan take the latest of the obligations on that
visit, including those inherited through reborrows. Apply the
[storage limit](17-reborrows.md) to the particular pointer whose
storage ends. In [append](51/grouped_clone.rs) the clone returns
on 5. Its borrow and the reservation for `push_str` last to 6.
The temporary String is dropped on 7.

**An unused arm can release a borrow at its entrance.**
The [independent check](../src/steps/audit/witnesses/holders.rs)
indexes possible later uses across the checked visits by compiler
switch and local. Follow the current visit to its last use and any
later dispatch that could have led to another use. In `across`,
one edge carries `r` to `read`. The other releases the loan on
entry. Check each end against its own compiler edge. At a storage
end check the primary effect at that instruction. Two ends at
one visible entrance can have different instruction positions.

**A later use would prolong every required loan.** Check the
[first conflict](45-conflicts.md) for each and take the earliest
in execution order. A [reservation](48-activation.md) can allow
a shared use before activation. In [read](48/ready.rs) it is
`y` that stops `r` on 10. The later call on `x` leaves that date
alone. At an insertion check all visits to the break.

## Where does the line change?

**Each transfer keeps the date of its producer.** A call with
borrowed inputs finishes at its own closing parenthesis. The
[page check](../src/steps/audit/listing/fields.rs) finds it from
the compiler's expression and the written head of the call.
In [Book::title](51/grouped_title.rs) the field address has a
different rule. Read the receiver from the compiler's address
span. The arrow leaves `self` on 8. The operand ends on 9 and
the statement on 10. [Moving both histories](../src/steps/audit/tests.rs)
to either closing parenthesis must fail publication.

**A loss stops the line even on another column.** Apply
[38](38-ink.md) at the activation on `b` in `before` and `after`.
On 22 the name `r` comes into scope and loses its use on the same
row. The double line leading to the change is pale. Above 28
the call is over. There is no new statement to insert there, but
one could pair the completed call with a copy of `r`. Rust rejects
the copy. The dashes have full ink. [Move the brace up to 27](page/stops.rs)
and no row starts between activation and scope end. The dashes
are then pale.
