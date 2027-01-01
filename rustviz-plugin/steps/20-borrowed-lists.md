# The addresses a list needs

Consider a and b of type String.

```rust
let books = vec![&a, &b];
let shelf = books;
let n = shelf.len();
let first = a;
let second = b;
```

Both owners are still there after the construction. Moving either
one before the length call fails. Moving both after it works. shelf
still has a vector to drop. Using it again at that point fails.

In [19](19-answers.md) a name can supply one reference with one
chain of ancestors. A single shelf can require two unrelated chains.
There is another difficulty even with just one position.

```rust
let mut books = vec![&a];
let last = books.pop();
books.push(&b);
let moved = b;
println!("{last:?}");
```

Rustc rejects the move on the fourth line. The last line needs the
borrow of b, even though last cannot contain its address. The
element lifetime of the mutable receiver reaches the result of pop.
Pushing requires the new borrow to reach this same lifetime.
Lengths, positions, distinct values, emptiness after clear and the
zero count in repetition do not decide these requirements.

## A and C · Keep two relations

1. Keep the actual supplier of each occurrence. The arrows into a
   list say which value, copy or address supplied **that input**.
   No arrow out of pop may purport to identify the value removed.
   Direct references retain the [pointer](17-reborrows.md) proof.
2. A use of a whole can require a **set** of issues. Keep them by
   identity. A lifetime can reach a name even when no address has
   travelled to it. The public question at a break is which uses
   keep an owner borrowed according to the compiler. Explain that
   relation without telling a student what is in a list. It is
   possible for one keeper to account for several issues on the
   same owner. Give the name once. Every issue still has an end.

The added types put references in products of 13. The leaf address
may be shared or mutable. An address can in turn refer to a product.
Keep the previous rules on finite types, distinct elided input
lifetimes, local data definitions, destructors and call signatures.
Variables of type &str can also get a literal. These need no local
loan. Read the literal itself at a written constant position.

At the type of each place distinguish **each** lifetime position,
in type order. A tuple juxtaposes positions, Vec, Box and Option
preserve those of the argument, and an address prepends one.
Under a mutable address every deeper position is invariant.
Named nongeneric data in the language may have no hidden local
lifetime. In particular the number of positions in Vec never
depends on its length. This convention bounds the records by the
same public type expression bound as in 13.

Use a fresh node for each position of an operand, and the same
nodes for all installations of a given local. Direct an edge from
supplier to required lifetime. A transfer goes position by position.
Add the reverse edge at invariant positions. Specifically

* An issue supplies the first position of its address. A reborrow
  also requires the earlier path. Taking the address of a whole
  preserves its inner positions. A load or store through an address
  uses the corresponding positions after the first.
* Match each input of a product to its own positions. Match every
  list element to the **same** element type. A seed supplies those
  positions exactly once. A length supplies none. An empty vector
  by itself contributes no issues.
* Match an operand to the formal instance at its call. Independent
  input lifetimes end there. In Box::new the argument supplies
  the contents. In a vector method use the element parameter of
  the actual receiver. In particular push supplies that parameter
  and pop supplies an Option of that parameter. A mutable receiver
  ties its element parameter both ways to the receiver's contents.
  Neither operation returns the lifetime of the temporary borrow of
  the vector. Formatting keeps the whole operand to completion.
* Separate a parameter's own lifetimes from loans issued here.
  No local loan reaches a universal lifetime in an accepted body.

These edges are the subtyping and well-formedness requirements of
the admitted operations. There is no projection into different
components, custom destructor reading a lifetime on the way out,
general lifetime-polymorphic signature or hidden mutable cell.
The calculation uses the **whole** system of constraints, even
edges from later statements. Work to a fixed point. Taking just
the issues physically present at a previous move would fail on pop.

Independently propagate actual compiler indices along the full
outlives graph of the default checker. Use the lifetime variables
of the actual locals and the compiler's use and drop relations.
Check the private array, box, call and formatting intermediates too.
In particular the existence of an implicit vector drop is not a
use of the pointees on this type language. Check the drop facts.
Even a saved argument and a later use of its supplier are separate
keepers. Match normal instructions, definitions, live uses,
activations and storage ends as in 19. Check the **entire** borrow
set before and after each instruction. A wrong lifetime path which
happens to have the same dates must also fail the comparison of
requirements for the individual holders.

## Time and the proposed edit

Separate reachability from duration. Each named receipt has a
definition and a last actual use, including a let inspection.
A saved element is due from its evaluation through assembly, a
saved argument through completion, and a result on its way to a
store through delivery. Account for the private transfer of the
boxed array in this last step of assembly. No break lies in it.
Read the last *use*, including the use of a receiver or argument.
A whole's later implicit destruction does not extend that use.

For one issue, consider the union of the live intervals requiring
it. Start at issuance. Stop at the **first hole**. Past intervals
cannot require an issue that has yet to occur. A later disconnected
interval cannot regenerate one that has ended. This is the early
region exit of rustc's Borrows on a chain. A write to a borrowed
base or retirement of a pointer can independently cut a restriction
short as in 19. At a break take each due keeper in this component.
Tie simultaneous ends by evaluation order of the contributing
operands. Record the witness of the last use and any earlier
restriction end separately. Backwards propagation from just the
children of a receipt in 19 no longer proves an end date. Compare
the component of each issue in full, including holes with no break.

For example insert a single read of old at one of these two cuts.

```rust
let mut books = vec![&a];
let old = books;
// here
books = vec![&b];
// or here
let moved = a;
let n = books.len();
```

The program and the first edit compile. With the second edit the
move fails. The earlier use of old would bridge a hole and join
the lifetime to the later use of books. So testing just whether
the owner *has already* moved is insufficient.

For an independent extra use at a cut, extend the current receipt's
interval up to that cut. For each reachable issue include this
interval in the union. A new refusal is possible exactly if the
connected prefix now crosses the first incompatible operation on
that issue, including its owner's death. A gap before the definition
of this receipt cannot be filled. A gap after the proposed use
cannot be filled either. Equivalently, look backwards from the
conflict to the last uncovered part. An extra use has to cover
that part and every earlier hole from the issue. This gives the
first cut where the conflict rules out use, possibly **before**
the conflict. Check by both directions. Continue to test the
access being inserted itself, the current restrictions, lookup,
assignment and later demands on a moved value as in 19. A fresh
replacement has sufficient lifetime and need not use the old value.
No operation on an element is offered by an answer about the whole.

## D and F · From answers to the page

For every delivery of an address distinguish the written borrow
from the copy or move of a reference. Use the same source and
destination convention as the [other positions](20-lists.md).
The line of an occupied list with an unusable lifetime explains
the conflicting use or end. It must not assert that the list moved.
The line of an owner says which holders require the loan, using
the name of a list, a saved position or the call as appropriate.
Keep a link to the final use. An end owed to an unnamed immediate
construction belongs at that construction. Do not invent a
variable or an extra move to carry its date.

The independent page reader starts at the typed program and agreed
operations of 19. Reconstruct dependencies, direct uses, saved
operands, time components, conflicts and edit answers before
reading a sentence. Re-read words and linked occurrences, arrow
roles, destinations, dates and closing marks against those answers.
The library meaning, English and the key still need human reading.
Actual edits test the argument about an added statement. They do
not supply the answer used to draw a particular function.

## What to read back

Use [add_a_book](20/lists.rs). On the line above `v.len()`, a and
b both name v as a keeper and give the date of that call. Neither
arrow into a call is a promise about what the vector contains.
There is a separate end for each loan. The v column can still have
a drop after a and b have both moved.

| Words or mark | Comparison made for this drawing |
|---|---|
| “An immutable reference to … goes into …”, “A mutable reference …”, copy or move | Written position, supplier, receiver, access kind and any weakening. Check a dashed shaft for an issue and solid for a transfer of an existing pointer. |
| “keeps … borrowed”, “keep … borrowed” | Distinct holders with at least one current lifetime requirement, including the appropriate number for a saved position. The line names the borrowed place and gives the kind. |
| “This borrow ends”, “The last of these borrows ends” | Number of distinct issues on this place and maximum date of the connected uses, including a later use beyond a pointer's storage. Links identify the last use. |
| “until it returns” | Completion of this particular call is the end. Omit those words if an address is kept, as it can be by push or Box::new. Check the actual end separately. |
| “is complete, so this … borrow … ends here”, “has returned, so …”, “still needs the reference” | Identity, endpoints, borrower and date of each restriction end. A storage end must also account for the remaining demands. |
| “Using … here would keep … borrowed across …” | This receipt requires the issue in question. Its use here would cross the indicated incompatible operation, possibly by connecting to later uses. The stroke is dashed until a new installation or the end of the binding. |
| “You can assign … a new value” | Permission for a fresh assignment at this exact cut. It says nothing about moving or reading the previous value. |

The page reader derives [prerequisites](../src/steps/audit/contract/basis/positions.rs)
backwards and [time components](../src/steps/audit/contract/basis/intervals.rs)
from the right. These comparisons take the typed program and
agreed operations of [19](19-answers.md) as premises. The program
and operation record must agree on the formal positions of a call.
The [source](../src/steps/written/parameters.rs) obtains them from
occurrences of type parameters. The [instruction reader](../src/steps/replay/parameters.rs)
uses the instantiated region identities. Each occurrence and every
date and offer in the words is checked against an answer. The
interpretation of the English and of the signs is the one reading
with the student's key. No parser can establish that the student
will understand “keeps … borrowed” as a lifetime requirement.

[Keeping books](20/keeping_books.rs) and [borrowed books](20/borrowed_books.rs)
give the [tests](lists.rs) real insertion points. In particular
compare the two positions of `&old;` in another_list. Try to move
b above the use of last in take_one. In mutable_pointers rustc moves
the first mutable reference and reborrows the second. The old pointer
is used at that very reborrow, even when its new address goes straight
into a list and has no variable of its own.

## When the same name gets a different value

In `let mut best = Some(&a); best = Some(&b);`, a use after
the assignment can only read the second receipt. The old value
needs no destructor. The page used to say that it couldn't check
the function if both Strings moved later. Rustc accepts that move
after the last use of best. The source reading had confused the
absence of a drop with the continued availability of the old value.

An extra use of a name can extend the lifetime of **its present
receipt** up to a cut. Restrict the possible cuts to the tenure
of that receipt. In the source reading there is already one
record of which receipt occupies each slot. Whenever it gives up
the slot, record the event that removed it. This happens once,
by a move, a replacing drop or the installation that displaced
it. If it never gives up its slot, the end of the binding is
the limit. A copy, a shadowing declaration and a store through
a pointer do not remove this receipt. A drop for the replacement
and the new write cannot both displace the same value.

This bound is for *hypothetical* uses. Do not shorten a real
obligation of a copy or an earlier saved operand. Keep one set of
lifetime positions per slot, since connections between receipts
still matter to the compiler. Compare the limit with the first
move, replacing drop or write to that local on the instruction
path. The page reader works backwards from the close through the
state changes of that slot. It can thus reject a false refusal
even when a later value of the same name is itself unusable.
The same argument covers an Option, a tuple, and a second result
of pop. It does not depend on the shape of the initializer.

A second `Some(&mut b)` can coerce its argument. On this
compiler the public mutable loan of b starts immediately.
Rustc then reserves a loan through the private address and
activates it on the instruction that consumes it. For Some
that is an aggregate assignment. For a call it is a terminator.
First prove the one local, operand and consuming instruction
of each saved position. Then require every private reservation
to activate on exactly that use of that local. In a list this
can mean array assembly even though completion comes later.
The check still ranges over the complete set of activations.
An older loan of the same place cannot reach the activation.

This does not defer the loan of b or alter a single word
about it. The compiler reading and the record of forwarded
addresses compare the intervening private step. The page
check recovers that step from the typed input, checks the
address of b and the complete duration of its restrictions.

## Why can last keep b borrowed?

In take_one, last got its value before the borrow of b. A
statement about what last contains would require knowledge
the caller does not have. A reason from the type is available.

For a single shared obligation held by an older receipt, trace
the two calls. The first takes a mutable borrow of a vector and
returns a value with its element lifetime. The second takes a
mutable borrow of the *same receipt* and accepts the later
reference at that lifetime. The element position of a mutable
receiver is invariant. The two calls tie their respective
input or output to that position. Require one such position,
a checked vector construction, an actual dependency on the
second loan and a later use by the older receipt.

Then add “because Rust uses one lifetime for the elements of
books” and link books. The page reader can start instead with
the loan of b, check the consuming argument, and work back to
the delivery into last. Compare its receiver receipt, formal
ties and links. Without that evidence keep the ordinary
restriction and date. A later borrow of a different vector, a
different receipt in the same slot, or just two methods named
pop and push cannot license this reason.

## What is the last use?

In best_book the page said that best was never used after
the first Some. Rustc sees a write on the next line and a
read of its result. The old claim required the same name to
have one value for its entire life. The end date was already
a date for a particular receipt. Reading that date twice
could never establish the stronger sentence.

There are two possible reasons on an arrow from a name.
Keep the old last-use line only in the absence of another
installation. Otherwise give the line of the next write to
the very same binding, even if the old value has been moved
out first. The arrow and its link still date the last use of
the old value. Count uses on a right hand side before delivery
to the left hand side. Shadowing has a different binding.

The page reader requires every named use to give the receipt
in force at that point. Inspect, read, borrow, load and store
each advance its last access. A destructor is separate. Check
the last access against the arrow and take consecutive full
states in the record of each binding, skipping moves. This
proves both absence of any use of the value after the arrow
and absence of any use of the binding before the next write.
Without such a write there can be no further use of that
binding. Check which reason is said as well as its date.

A use named at a storage end is already a use of the old
receipt after the end. Permissions at a break concern the
receipt installed at that break. Neither can use the new
installation as evidence about the old one.
