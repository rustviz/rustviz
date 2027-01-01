# From a choice to a borrowed result

For the later rules on choices carrying references, see
[36 with 19](36-with-19.md) and [their combination with returned
references](51-joined.md). The argument here starts from step 22.

In [choose_then_borrow](36/choose_then_borrow.rs) follow each of the
three ways to install `answer`. One arm moves `s`. The other two leave
it for the closing brace. In `display` the caller gets one String on
any normal return. It lends that String to `view`, prints the slice,
then asks for exclusive use.

## Check each function at its own boundary

**Every path has to satisfy the complete interface.** A choice still
requires the [ground language of Step 22](22-match.md). No reference
local, borrow or formatting record can enter its paths. Check those
conditions on the [written tree](../src/steps/written/branches.rs)
and again on the compiler body. This leaves the [common continuation
argument](21-if.md) unchanged.

There can still be obligations. The compiler assigns the lifetime
parameters of `choose` two different universals. On **every** visit
check the same bound between them. On the first visit check the
application of `fresh` as well, with its own two fresh regions. The
[interface comparison](35-constraints.md) checks declarations across
the entire body. [Replay](../src/steps/replay/loans.rs) checks each
call at the terminator actually visited. A call on a shared suffix is
therefore checked on each path reaching it. The carrier inventory
stays empty on all paths. No step uses an interval across a choice.

At a call, assume only the checked signature and normal return. A
callee may use a choice while its caller handles references. A body
outside the lesson can still supply a checked interface.

## Keep every issue of a returned value

**A shared result can require several loans when read through a copy
or converted to a slice.** Combine [Step 30](30-results.md) and
[Step 34](34-coercions.md) by retaining the union of public issues
from the selected inputs. A shared reborrow of a shared reference
adds no loan to the compiler's borrow set. A slice through String
changes the referent type and checks the two edges of its implicit
call. Both operations preserve the supplying issues.

**An exclusive reborrow can add a private loan but cannot supply a
returned reference here.** [Step 16](16-exclusive.md) requires
independent elided input lifetimes and a ground output for a
signature with a mutable input. The source walk also excludes a
mutable argument reborrowed into a shared input of a call returning
a reference. Thus the chain of compiler issues forwarded through a
mutable pointer ends at the call. It need never be combined into a
result. Compare [separate](36/separate.rs), where the last function
is inside and the four cases that cross these boundaries receive
notices.

For each carrier track its ordered list of compiler issues. At a
shared result start with the public union in issue order. On a copy
retain the list. On a reborrow append any newly issued loan. Check
the projection onto public issues against the origin requirements
and the entire set against the loans reaching this region through
the compiler's [constraint graph](../src/steps/replay/loans/relations.rs).
Require no repeated compiler index. The union over live carriers and
private formatting operands must still agree with the compiler at
each primary effect. In [during_push](36/during_push.rs), `first`
still permits a copy and a slice while the reservation for `push_str`
permits reads. That reservation becomes exclusive only after the
read has finished.

## Date every conflict before selecting the first

**Two owners can give the same result different reasons for losing
access.** In [two_changes](36/two_changes.rs) `r` and `q` need both
`a` and `b`. The print is the last actual use. Trying to read either
reference after line 13 would prolong both loans. The conflict with
`b` occurs at the activation on line 13, before `change` borrows
`a` mutably on line 14.

The [source walk](../src/steps/values/carriers.rs) tracks outstanding
issues separately even when a mutable call keeps the same value
receipt. Record the first obstacle per issue before the reference's
scope ends. Compare these conflicts in execution order, including
storage ends at the intervening cuts. Independently, replay scans
the continuation of each required loan up to both storage ends,
using the compiler's actual borrow kind and activation point.
Compare the full list as well as the first loss. Equal conflicts
retain issue order. Two borrows of one String in `same` give two
issues, a single holder name and one conflicting operation.

**The change of stroke belongs on the conflicting owner's mark.**
The [drawing](../src/steps/page/describe.rs) finds the issue with
the recorded first loss, then the release of the activating
reservation on its owner. The [reader](../src/steps/audit/contract/results.rs)
starts with all the requirements and checks the operation against
each candidate owner. It locates the activation by the actual
reservation and verifies its [height](../src/steps/audit/tracks.rs)
at the direct arrow or distinct end mark. Neither step assumes that
the first argument supplies the conflicting owner.

[Focused tests](joined.rs) check the two histories, three visits,
slices and notices. The [delivery checks](../../rustviz-lib/tests/delivery.rs)
try edits of the program at every offered break. They challenge the
rules independently of the diagrams.
