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
