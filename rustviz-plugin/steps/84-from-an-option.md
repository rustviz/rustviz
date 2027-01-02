# An address passed inside a value

    let mut books = vec![&red, &blue];
    let title = books.pop().unwrap_or(&other);
    books.clear();
    println!("{title}");

Here pop has the form `fn(&mut Vec<T>) -> Option<T>`.
The address of the list lasts through the call to pop.
The returned option has a separate position for the
lifetime inside T. The second method has the form
`fn(Option<T>, T) -> T`. Here T is `&String`.

If the three Strings are mutable, try clearing one of them
just before the print. Try dropping the list there. Both
items on the shelf have the same lifetime position in the
type of the list. Using the result needs that position
and also the default. The receiver of pop is no longer
needed. This follows without predicting what value the call
will return. Even knowing that the list started empty or
that the receiver was constructed with Some would give no
license to shorten one of those uses.

## When a complete type parameter is a reference

Use the [signature rule](84-library-calls.md). A bare
parameter T in the output has all the positions of the
type supplied for T. When that type is a shared reference,
its first lifetime occupies the outer position of the
result. Pair that position with **each occurrence** of
the parameter in an input. A reference in place of a
different parameter U has a different position, even
if erasing the two lifetimes gives identical types.

Each such input has one range to link to the result. For a
direct address, follow the existing address rule. If T is
inside a value, the edge into that position opens a stored
address. As in [taking a reference out of a list](84-passing-a-title.md),
this relation keeps the contents borrowed without using
the container as a pointer. Continue through a later assignment,
choice or call on the address. Keep the ordinary interval of
each operand. An earlier use can end before an assignment
that starts a new interval for the very same lifetime position.

At an input to pop, the outer borrow and the contents have
different positions. They can be required by one call without
being required by the same use of its result. Apply the rule
on type parameters once per application. This handles a chain
of calls even when the intermediate value has no name.

## Independent checks

The source account assigns positions as it reads the template
and the compiler's type arguments. The instruction account
has the actual regions of the instantiated function and the
operand and result locals. Check where the first result
region also occurs in the inputs. For a stored address read
the corresponding region **inside the actual operand** and
verify the edge at this call. Require all its loan constraints
at the destination, separately from the ordinary direct inputs.
The same reachability and liveness check covers copying the
result and passing it on. Replacing that operand by its first
field, ignoring it when the delivery is a literal, or equating
the borrow of a list with the position of its contents would
fail different parts of the check.

Recover the result parameter and the argument ranges from the
resolved declaration when checking the published marks. Trace
each required lifetime from the consumer through its position
in the result, parameter and input. The checks of the actual
suppliers and of the use intervals are independent. A later
use in a different arm can prolong a loan through the type of
a common destination. It cannot choose the address delivered
on this arm.

## Questions for rustc

On the pinned compiler the clear of each of the three
Strings gives E0502. Dropping any one gives E0505. Dropping
books works. With a single saved address and a default the
two edits are refused for both inputs, including after an
assignment of a new address into the original option when
the earlier result is still used. Without the default, if
the option is replaced before the extraction and the old
contents have no further use, the earlier loan can end.

Take a `Result<&String, &String>` instead. The successful
and error positions are independent. At a use of the
successful value after unwrap, changing the error String
is allowed. After unwrap_err the answers are reversed.
These are tests of the type rule, independent of which
constructor will give a normal continuation at run time.
A move can be refused for a further reason. Moving a
String immediately before putting its address into the
option gets E0382 even though it is free of loans there.

## At the arrow

An early version said that using title would keep blue
borrowed after `entry.unwrap_or(&blue)`. Entry had been
filled with a borrow of red. The two columns gave both
restrictions and rustc refuses either clear. The arrow
needed to mention red too.

Give each reference result its own first lifetime position.
Read the loans reaching it through opened positions. Use
the call's inputs and the selected delivery at this call.
Reading the destination name instead can also give the debts
of a later replacement, or those of another possible
producer of that name. Keep these two accounts separate.

The set of lifetimes alone has no dates. Require an issue
by this point and no local end before delivery. A subsequent
push can belong to the same region and the loan of an older
entry can have ended. Neither is a claim about an active
loan at this call. Combine the remaining names with the
direct inputs in issue order. Group alternatives over visits
at this written call as for all other result arrows.

## Two dates to try

    let mut entry = Some(&red);
    let first = entry.unwrap();
    entry = Some(&blue);
    let second = entry.unwrap();
    println!("{first}");
    // Try red.clear() here.
    println!("{second}");

In this order rustc refuses the insertion with E0502. Move
the print of first to just after its definition and the
insertion works. These are the first two functions in
[using an entry twice](84/using_an_entry_twice.rs). The
type connects both uses of the slot. In the first order
the two intervals overlap. In the second order the first
loan can end at its print. A separate borrow of red for
another purpose cannot prolong this particular loan.
Keeping a copy of the very same address can.

A second call can have a direct mutable argument as well
as an argument from unwrap. See
[reading an entry](84/reading_an_entry.rs). After

    let other = Some(&b);
    let title = keep(&mut a, other.unwrap());

try clearing a and b separately before using title, with
both parameters and the result sharing a lifetime. Rustc
gives E0499 for a and E0502 for b. An incoming edge for b
is required even though the local result of unwrap has no
column. To verify that sentence on a finished page follow
the two result arrows and their argument ranges on that
visit. From the whole argument use its incoming arrows up
to the delivery, taking account of release arrows. The
reader checks the reported permissions by compiling edits
to the original program. The internal proof uses the
compiler regions and the declaration independently of
that reading of the finished picture.
