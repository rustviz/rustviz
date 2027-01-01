# A reference copied out of a list

In [first_book](84/copy_the_title.rs), Rust allows clearing and
then moving books before printing title. A read of title after a
change to either red or blue is refused. In particular a literal
zero as the key does not entitle the page to choose just red.
A claim that the print needs the address of books would forbid
a move the compiler allows.

## Two lifetime positions

Write the type of the elements as `&'book T`. Opening the
subscript takes `&'list Vec<&'book T>`. The private return of the
library call has type `&'list &'book T`. The dereference reads a
value of type `&'book T`. For it to be a copy the element itself
must be Copy. For example, an exclusive pointer cannot be read
this way. Using the returned address to **borrow** the element
would have a different type and a different consumer.

Keep both positions and every position below them. The [type
readers](13-wholes.md) already know how to describe a reference
as an element. Use that description inside the private address.
No public variable has to hold a reference to a reference.
Check the actual types, the shared method and the one-use
assignment at the brackets as in [84-elements](84-elements.md).

The outer position gives exactly the address proved for an
ordinary vector selection. Keep its loan through the dereference.
For the delivered value, remove just this first position. In
particular, the first position of the delivered reference is
the first *element* position, never the outer position of the
method return. Copies, calls, moves of the vector, and the
installation of another value in a name must all preserve the
distinction.

## Which earlier owners matter

Use the [position relations](20-borrowed-lists.md) on the
ordinary visit. All the inputs to a vector meet at one element
position. A copy of the element supplies that position to the
recipient. Keep a selection as its own origin, even if the
set of local obligations is empty. For example, a function
parameter and a literal title are different suppliers. Neither
one incurs a local loan. Never turn the result into a reference
to the list, a fresh issue against one guessed element, or a
literal solely because the set is empty.

Use reachability to compute potential requirements, and the
connected intervals at actual uses to determine the dates.
The lifetime positions are not ordered like evaluation. In
particular an update later in the same body can supply another
issue to the same element parameter. A name cannot keep an
issue alive before it is issued. End dates and the answers to
a new statement must respect holes in the intervals. Charging
all the loans to every use of a vector until its drop would
give the wrong answers even for a vector of two elements.

## What can be checked independently

Use the compiler's actual regions of the destination, private
pointer and receiver, and the constraints at the return and
copy. Match each first position by type and occurrence. Check
the source of the address, its last use, and the set reaching
the inner position separately. In particular a second read in
the same statement does not license exchanging their addresses.
The assignment of a copied reference has two responsibilities.
It completes the use of the private address and establishes
the supplier of the destination. The page reader must check
both even when no later use is written.

The function sign names the element and the name receiving
the copy. A subsequent use can have to keep several owners
borrowed. Give those owners at their own columns where their
issues reach the name. The continued use of the name does
not by itself prevent a change to the list. The insertion
test for such a change belongs to the column of the list.

## How the two accounts can disagree

For a loan from inside the list to supply the first lifetime of
a reference, the path through the lifetime positions must cross
a dereference of the private address. Keep track of traversing
that edge. An ordinary loan supplying an address without such an
edge has its usual obligation. Retaining both kinds of evidence
matters when the same loan is available by more than one route.
For example, a copy of a reference can have an empty set of
direct issues yet still need an owner named by an element
position. The existing period for each installation of a value
dates requirements of its positions. A receipt of the copied
reference is one such installation.

Read the corresponding information from the compiler starting
at the actual projected assignment. The second lifetime of the
source must be the first lifetime in the element type. The
constraint into the destination must occur at that use. Follow
the compiler's reference transfers from the destination. Check
that these loans and the ordinary suppliers together account
for the whole set at the first position. The last-use test for
the private source still needs its original set, including a
loan against the list. Using the first lifetime for both ends
would keep books borrowed too long. Dropping the first lifetime
from both ends would miss the borrow during the key.

The argument for reading through an address applies to an
actual copy. In `println!("{}", books[0])` the compiler can
instead *borrow* the element for display. In a call taking a
reference it can borrow through the reference. The claimed
value transfer and the date of its completion both need their
own instructions. Neither case follows from the brackets alone.
