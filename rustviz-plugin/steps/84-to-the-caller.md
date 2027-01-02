# Which loans reach the caller?

    fn first(p: &mut String) -> &str {
        p.push('.');
        &p[..1]
    }

The loan for push ends in this body. The one used to
index p has no end here. A use of the returned address
outside the body requires the second loan. One name can
supply both without making their ends equal.

## The return is a destination

Use the ordinary expressions for both the supplier of a
reference argument and the supplier of a reference result.
A mutable call result is a value with its own address. The
compiler can reborrow through that value before delivering
it to its recipient. Put each such step, including its
storage bound, in the same sequence as the forwarding of a
written address or of a block result. Only a loan through a
drawn name needs an opening on that column.

Read the result twice.

* Start with the actual expression on the selected visit.
  Follow the inputs that its signature requires. On arriving
  at a public loan keep the heads and their earlier loans
  distinct as in [the argument rule](84-through-a-call.md).
  The returned public loans are the ones through the
  parameter receipts that have to remain live for the caller.
  There may be several, even for one returned address.
* Start at the return place in MIR. Follow the defining
  instruction, its region edges and its reborrows. At a call,
  check the actual operand matched to each relevant formal,
  the lifetime of the result and the link from the result to
  its recipient. Require the same public loans. An unrelated
  earlier call can have an argument in the same position.
  Its destination and its private lifetime are different.

For each instruction, the regions on a sequence of
reborrows must meet and the instructions must carry the
expected loans. Check the entire set flowing into the
promised output lifetime over the graph. Compare it with
the union reaching the return place by the actual transfers.
For a single visit take the portion issued on that visit.
A loan for an earlier push does not reach the promised
output. The reverse direction can occur. Because the
promised lifetime is also the parameter lifetime, its loans
reach the parameter and its uses. A loan at the final
expression cannot start restricting edits before its issue.
Check the earlier loans and their local last demands as in
any other function.

## What the page owes

Each name reaching the boundary through a reborrow has a
restriction ending beyond the local picture. Check both
the presence of that restriction and the absence of a local
release. In a call the first transfer identifies the loan
of the argument. The result transfer tells who receives it.
Do not infer the identity of a pointee from the set of
required loans. A shared result can keep an exclusive
input live across the boundary.

The checker reconstructs the required set and its relation
to the return place. Changing the return to an earlier loan
of p, removing a selected input or losing a forwarding
instruction must fail even if those loans have the same
type or the same source line.

## Two calls and no name between them

    choose(c, &mut red, &mut blue).push('!');
    let q = view(same(p));

The input of push has a supplier, the call of choose. There
is no installation in a source variable in between. Each
mutation of a *named* place needs a version of its contents.
For this receiver the version would identify an input of
choose as the object changed by push. That information
is absent from the signature. As for a [named
winner](89-winner.md), give the result one identity, fresh
at the call. Start keeping versions for it if it is installed
in a name. If it goes straight to another call there is no
named version to carry over. The mutable input still needs
all the loans of that address until the new call. A later
use of red follows its delivery into choose. It cannot
attribute a change of contents to push alone.

The requirements of a returned address need not correspond
one for one to the arguments of the outer call. Follow each
required input back to the value supplying it. On finding a
call take its own selected inputs. Continue to strict earlier
producers, including the private reborrows at each step. A
call just using a reference as an argument has no such edge
to its output. In the second example, distinguish the
mutable reference produced by same, the shared reborrow
sent to view and the obligation on *p from the original
input of same. The first two carry the same obligation.

In the return case repeat the check at each intervening call.
Start at the last installation, reconstruct its defining call,
take the tied operands from the particular formal occurrences
of that call and walk back to each producer. Check where each
argument was saved, the ordered region edges to its formal,
the output edge and the unique promise to the caller. Check
every forwarded step even if the page has only one arrow
from the first function to the next.

A call can produce a mutable address which is passed on
immutably. Keep the declared type at the producer. Keep the
adjustment to immutable with the delivery, including the
lifetime of the private address it borrows through. The
thin arrow carries the immutable reference. The earlier
mutable loan stays required. A return to the caller has no
local end arrow. In particular the absence of a local end
arrow for a call cannot by itself imply that the loan ends
when that call returns. The key should point to the borrow
and result explanations for this information.

## Checks

The two lessons in 84/returning_a_title.rs and
84/passing_the_title.rs separate the first loan, the
borrow between calls and the loan owed to the caller.
The installed reader in common/page/loans/returns.rs
starts at the public return and follows the arrows
through the arguments. It also checks the permission
still claimed at each source. The negative controls in
audit/tests/answers/outgoing.rs change a required source,
a private forwarding step or the delivery on the page.
These are tests of the argument above. In particular,
accepted edits alone would not establish that a page
had paid every loan or drawn every arrow.
