# Comparing two titles through references

In `let first = &a; let last = &b; let same = first == last;`
the method receives two addresses. The left one borrows first,
which itself contains the reference that keeps a borrowed.
The right one has the same two obligations for last and b.
Either older loan can end here. A later use of one pointer
can keep just that older loan alive. Neither String moves.

## Whose address?

Use the [comparison](20-comparisons.md) check on the operation
and its ordinary result. Read the adjustment on each actual
operand. Record the shared address of the pointer at this
argument position. As in [a conversion](20-call-conversions.md),
the supplier's type is the type before this last step. The
result of taking that address is a private pointer to a pointer.
It can never be installed in a binding by this rule.

* For an address of a name, read the place, its receipt and
  its shared loan. Use the two paths already used in printing
  a pointer. The argument needs the loan of the variable and
  may also keep a second family of loans alive through its
  contents. The same rule applies to the explicit address of
  such a variable, for example `books.contains(&page)`.
* For `&a == &b` the inner addresses are fresh. The shared
  loan of the temporary pointer has no student column or
  possible earlier user. The one loan from a, the one from b
  and their respective deliveries are still owed. Even on
  two occurrences of the same name only the compiler can
  say whether each is a new loan. A mutable pointer on the
  right can be reborrowed into a fresh pointer first.
* For the literal in `a == "Book"`, the compiler can promote
  storage holding the literal and its address. This operand
  never reads a name. Check the selected promotion in this
  body, its inner value, type and source range, the address,
  the sole consumer and the return. Only that written
  constant at this argument can pay for this silent input.

## Two paths to the call

From each actual call operand of type &&T or &&mut T work
backwards. Check every occurrence of the outer private local,
including its entire storage. A shared reborrow may intervene.
Require the actual place addressed or the actual promoted
constant. Keep the public identity of that place separate
from the temporary. A comparison cannot consume a third
address or keep either operand as its result.

For a pointer variable, match the inner lifetime of every
outer pointer to the original pointer's region at the actual
address or reborrow instruction. Check its ancestors against
all loans reaching that inner lifetime. Carry them through
the return with exactly this argument as their holder. All
deeper positions, for example in a reference to Vec<&String>,
still have to pass the independent [whole value
checks](20-borrowed-lists.md). Exclude the two pointer
lifetimes from that account only after proving their separate
paths. For the promoted case neither can require a local loan.

Demand and compare both families at every instruction with
the live loans, and require the final edge to this very input
of the operator. An end of the outer loan can accompany a
later end from the call to the original String. Keep the
release order used in printing. Never promise that the inner
loan ends just because the outer one does.

## On the page

The page reader recovers the adjustment from the compiler's
types and the expression at this position. It requires the
ordered operands, proves the two obligations from the actual
receipt of the pointer, and verifies the latest use of each
loan by all its holders. The thin dashed arrow is a borrow
of the variable itself. A reborrow through a mutable pointer
has the access of the reborrow and the words “what … points
to”. A copy arrow cannot pay for either. The links to both
ends of an argument and the separate returns still belong
to those particular loans. Only the interpretation of the
comparison operator, the key and the English needs the
human reading. No conclusion about equality is drawn.

The operation decides which right operand is saved. On the
pinned compiler an ordering of two &String names can first
take a shared reborrow through the right operand. BorrowSet
issues no loan there. That input reads the existing pointer
as in `&*last`, with its copy arrow. An ordering of two
&mut String names can instead make a fresh mutable loan
there. Equality can take the two slot addresses directly,
even when both names contain mutable pointers. Check actual
adjustments and issues, without a table keyed by operators.

For an address of a private pointer, prove its one definition
and one address use in storage. Require the BorrowSet issue
of that address and an edge from the original pointer's
lifetime into its new position, even if that position has
no named ancestors. Carry the inner issue through the call
as the argument itself. The extra outer lifetime is always
a fresh input binder. Check that it cannot feed another
parameter before skipping it when matching the argument to
other lifetime positions. In a constant promotion any shared
reborrow must read the very literal just checked and supply
the next address, with no extra statement or local.

## Who may change the String?

In `&mut a == &mut b` both inner loans are exclusive.
Each delivered argument is a shared reference to one of
those pointers. The comparison cannot write through that
reference. Keep the thick dashed arrow for the borrow
of a. The sentence says the call receives an immutable
reference and a stays mutably borrowed until it returns.
The compiler account finds the outer mutability at the
terminator. The source account and the reader separately
use the kind of the pointer transfer to withhold a write.
They also require the exclusive issue and its duration.

See [comparing titles](20/comparing_titles.rs) and
[finding titles](20/finding_titles.rs). At a break after
an ordering the two older borrows can end on different
lines. In `later`, b can move before a. In the compiler
tests remove a lifetime edge at the definition or the
call. In the page tests change a literal in both histories
and in the written argument even though its spelling
does not contribute a single arrow. These checks exercise
the two boundaries of the proof. The code that recognizes
a particular promotion shape on this nightly and the
choice of human words for a double reference still need
review.

## Can a program tell?

Yes. Run [one_ticket](20/one_ticket.rs) with the pinned
compiler, edition 2024. Both comparisons use `first` twice.
The safe function `std::ptr::eq` tests the addresses of the
two pointer slots in the comparison. In equality they are
the same slot. In the ordering the right pointer occupies
a different slot. The two assertions pass. Both slots
still contain pointers to the very same Ticket.

Why the extra implementation for &mut Ticket? Rustc tries
to find the expected type of the right operand before checking
that operand. With only the first equality implementation
rustc makes a reborrow even for equality. Adding the second
leaves a choice, as in core's two equality implementations
for &A. The program's check depends on that set of choices
and this compiler. The rule in the lesson follows the
adjustments and actual addresses in each program.

In the particular case of two shared String references
I know of no statement a student could insert to distinguish
the two treatments of the right variable. A comparison
method on another type can tell. For a mutable String
reference, even rustc can tell without a method of our
own. In `fn same(a: &mut String) { let equal = a == a; }`
the two slot borrows can coexist. Changing the operation
to `a < a` asks for a mutable reborrow through a during the
first slot borrow. Rustc rejects that change with E0502.
