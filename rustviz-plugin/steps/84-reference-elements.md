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

## A repeated requirement on the private return

The first trial of first_book exposed an extra constraint.
At the lookup the element lifetime outlives the outer lifetime
of the return. The outer lifetime thus sees three loans, of red,
blue and books. Counting only a direct loan of books there gave
an incomplete check. For an issue outside the direct chain at
this address, require it at the interior position of **both**
the actual receiver and the private return. The input and the
return already owe that loan over their whole periods. This is
the same test as for a conversion of a borrowed list. At the
dereference only the inner lifetime transfers to title, carrying
red and blue. No such exception is made for an unexplained loan
on title.

## Words from the loans at this line

The sentence about two owners belongs on the lines for the
owners. In [first_book](84/copy_the_title.rs) the title requires
loans against both red and blue. On L13 the student can already
clear books. Even on L15, after moving books, Rust rejects adding
a change to either book. On L16 it allows both changes. The
subscript has only the short borrow of books. The name copies a
reference. Its type and its supplier are useful facts even
when every book name is a string literal, as in
[reading_list](83/reading_list.rs).

In [later_book](84/books_in_use.rs) blue is *not yet borrowed*
on L6. Changing blue there succeeds. Immediately afterwards
the same edit fails with E0502 and the pin points to L6.
The additional sentence cannot be based on the set of reachable
lifetime positions alone. On a visit, collect the owner columns
whose current demands name this installation of title. Say
“red and blue stay borrowed while title is used” only where
both are currently required. One owner already has the ordinary
sentence about that owner. A reference copied on from title can
also require both. Each installation has its own dates.

For the page check, start at the original issues reaching the
installation. Intersect with the loans already made and still
needed there. Check both names against the columns, and the
sign and links against the selection. At a join, a difference
between the incoming obligations still needs the ordinary words
for different ways. The grouped sentence makes no claim that
one particular book is the one selected at run time.

## Following the arrows in the installed page

An edit after both calls to push in later_book can make *two*
older conflicts visible. Inserting a read of books at that point
requires red and blue. The second entered the existing list in a
method. Looking only for arrows whose tips are at the name of the
list would miss blue. The input showing the mutable receiver is
evidence of a route back into that list. The other inputs at the
same call supply possible loans for its contents. At an element
copy follow the address of the list to its inputs without counting
that transient borrow itself as the origin of the copied value.

These routes give candidates for the diagnostic spans. Check an
actual loan against the issuer, and the conflict against the
operation and both spans in the compiler's answer, as for other
carriers. Include only arrows up to the break on the same visit.
In particular no later push or borrow on a different arm can
explain an extra conflict now.

## Two shelves and one name after a choice

Take one reference out of each of two different lists. Choose
one of the names with an if expression. Print the chosen name.

```rust
let day = vec![&red];
let night = vec![&blue];
let first = day[0];
let second = night[0];
let title = if ready { first } else { second };
println!("{title}");
```

The page lost the drawing in this case. On the first arrival the
account of the written program gave title only red. Rustc gives
its lifetime both red and blue. With mutable owners an added push
on either book after the choice gives E0502. Inside the first
arm before delivery it accepts a push on blue, even if first has
already been copied into another name private to that arm. Inside
the other arm it accepts a push on red. Moving the subscripts
inside the arms gives the same answers. Taking both books from
one list makes *both* edits fail inside either arm.

The mistake was treating the lifetime of an element as a
property of a walk. A name has the same lifetime positions
throughout the body. Use the same positions on each visit, and
add every transfer at the typed positions it connects. This
includes loads and stores, formal parameters, and the step from
the inside of a private address to the first position of a name.
A private intermediate only connects those positions through the
edges of the operation that made it. Copying those edges for a
second visit does not add another named position. Reachability
through a chain of named transfers may use edges on different
visits, just as for the [ordinary first position](84-joins.md).

The loans **issued** on one visit still belong to it alone.
Keep the actual uses and installation periods on that visit too.
In particular, a loan of blue can reach the position of title
on the first visit even if that visit has a hole between the
last use of night and delivery to title. A disconnected interval
does not revive that loan. For an edit at the join both arrivals
must allow it. A change to blue still fails on the other arrival.

The written calculation propagates each visit's issues forward
through all these constraints. To check the answer pull a demand
back to the names it can require. Between named positions, trace
the prerequisites within one operation sequence. Collect these
relations from every sequence before answering the question on
any of them. Keep the evidence that a relation goes through an
element copy, even if there is also a direct path. Only source
loans on the actual walk answer the demand. The compiler check
has its own constraints on the lifetimes of the MIR locals.
