# Lending the contents for one call

In `let name = first + &last;` look at the two String
columns. The first ends its ownership. The second lends
its contents to the call. The result is another receipt.
In `first.push_str(&last);` the second argument has exactly
the same conversion. The first String stays with first.

## Arithmetic that calls a method

A resolved Add has two actual operands like a
[comparison](20-comparisons.md). Use the method interface
with its two instantiated types. This time read Self by
value and evaluate the second operand as a call argument.
Require the [actual result](20-literal-words.md), which
can be an associated type. Do not infer a move from the
symbol. The receiver can have a Copy type or be the result
of another operation. A second `+` takes the first result.
For AddAssign check the mutable receiver and its activation,
the second argument and the unit result. An ordinary
primitive compound assignment still evaluates the right
operand before accessing the target. An overloaded one
evaluates the receiver first.

Use ordinary call deliveries, including the saved argument
while the next argument runs. At publication require the
operator token, trait item, ordered operands and the
compiler's expression type. The comparison rule still
requires a bool. The plus sign promises no particular text.
No new description of a result is needed.

## The two ends of a hidden conversion

Consider a shared address of a String passed where the
callee asks for &str. Rustc dereferences the address, uses
the standard Deref operation, and borrows the str place.
In `books.reverse()` the initial loan of the Vec is
**mutable immediately**. Its DerefMut result supplies a
second loan, this time a reservation through the returned
slice. Thus a mutable use of a Vec and the reservation for
its slice are different events. The method can need both
through its return. Only the first has a public owner.
The fact that a slice can have no elements changes none
of these obligations.

Restrict this rule to a complete argument. Determine the
standard source type, the target place, the mutability of
the dereference and the exact reborrow from the adjustment
sequence. A builtin dereference of an input reference may
precede it. Its shared read or reborrow has the same owner
it had before conversion. Store the identity of the
converted input at that position in the call. The type
of its supplier describes the address of the original
object. The conversion is a separate obligation.
It cannot turn a read of one name into a read of another.
For a temporary supplier keep the actual destruction
obligation of [20-receivers](20-receivers.md).

On the instruction side require one call to the language
trait Deref or DerefMut with the standard String or Vec as
Self. Check the actual input, output and item type. Require
the reborrow of exactly this returned place, then consumption
at a definite argument of the ordinary call. Follow actual
locals and count every occurrence, including storage.
A user implementation returning an unrelated static view
would make this account invalid. A conversion producing a
named slice would need a different account of its delivery.
A hidden result cannot escape to any binding on this path.

Require the input's last use and the result's definition
on the conversion, and the two edges at its exact location.
An intermediate region connects them. It is fresh for
that one operation. Where the element type has lifetimes,
additional edges can require those regions to outlive
the borrow. Check the actual dependencies of the inner
positions too. The reference proof follows the same issue,
its ancestry and the particular saved operand into the
result, through the last reborrow and up to the outer call.
Check every private loan and point of activation. The
liveness comparison at each instruction still covers
all issues. Only an argument of an admitted interface
can receive this operand. The outer loan cannot be tied
into a returned value under the independent input rule.

The standard String and Vec implementations in the pinned
alloc library give a view into that object. See also the
argument for String conversions in step 34 on the branch
for returned references. Here there is no operation that
can install the converted pointer, retain it in a named
value or return it to the caller.

## What needs a comparison on the page

Use the original arrow from the owner into this call.
A shared address of a String taken to supply a str still
borrows that String. An already existing pointer supplies
a view of its referent. It does not send a copy of
a String into the call. Require the right operation and
the visible supplier in each position. Check the access
word against the initial loan, the dates and links against
the owner and the call, and the release against the
last obligation for that very supplier. When a private
reservation through a slice follows an immediate mutable
loan of the Vec, the page must say that the Vec is already
borrowed mutably. Never offer the earlier reads a direct
reservation would allow.

The page reader recovers the ordered inputs and the
position of every conversion, even when there is no new
mark for the intermediate pointer. It checks any ensuing
reborrow against the new destination. The interpretation
of the standard implementations and of the terms “borrows”
and “is copied into” needs one human reading. Actual edits
test, independently, which uses rustc permits at a break.

## Two routes to an element loan

In sort_titles the receiver has type Vec<&String>. On this pin
the lifetime of the element outlives the newly instantiated
lifetime of DerefMut, and that lifetime reaches the outer
lifetime of the returned slice. Its inner position also
requires the loan of each String. The two routes lead to
the same obligation. Neither String is the parent place
of a reborrow of the vector.

Require all address ancestors as before. For a private result
or its sole reborrow, subtract the ancestors from the set of
loans reaching its outer lifetime. Every remaining loan must
also reach an inner lifetime of that same pointer and of the
actual input pointer. The two positions on a local have the
same use interval. Proving the extra route is therefore
redundant for duration. The ordinary check on inner positions
still requires the full set at each instruction, independently
of whether a second route exists. No other local qualifies.

## What goes on the arrow

In make_label, last is a shared reference. The first pointer
into the conversion is a shared reborrow of its referent.
As in [the typed copy](10-shared.md), this starts no new loan
of an owner. Each private pointer is a separate local in the
instructions. Require the very same origin and the same list
of address ancestors at delivery. Check the exact operand at
the call and the end when that use is last. There is no way
in this argument to describe a new grant of access by last.

The public transfer is a thin solid arrow and “last is copied
into +”. This says what happens to the reference. The conversion
can change the pointer type, its bits and even the address it
denotes. No such identity is being claimed. An interpretation
of the arrow as a new loan would also owe a matching end which
rustc never issued. Keep the same copy rule and check both
positions even in `books.starts_with(books)`.

A mutable base gives a different answer. A shared reborrow
through it, as in extend, needs a thin dashed arrow. A mutable
reborrow, as in ordered, needs a thick dashed arrow. For both,
require the compiler issue, the place reached through the
pointer and the distinct end of this very loan. The page check
compares both the access words and the stroke. What the term
“copy” means for a forwarded shared reference is a reading of
the key made once, for all the calls in this lesson.
