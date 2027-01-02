# The name of a waiting value

[116](116-waiting.md) applies to the list, the private addresses
in a formatter and the values in a promotion. All three can be
in flight in one statement.

```rust
let sizes = vec![if ready {
    let title = name.clone();
    title.len()
} else {
    0
}, name.len()];
println!("{} {} {}", sizes[0], 2 + 3, name.clone());
```

On one visit, `title` drops after the first number is known.
There is still a first number. In the print, the first field
borrows a place in the vector. The second takes the address
of a promoted number. The third has to keep the clone.
Their lifetimes and their sources differ. Cloning the same
name twice or writing the same sum twice must still give two
different inputs.

## Which input?

1. Use the typechecked expression, a position in its enclosing
   operation, and the selection of branches on this visit.
   Distinguish a read of a place, a conversion, and a use of
   the result even when the ranges coincide. On a family keep
   the entire range and the operation. A range's first byte
   can start a search in ordered disjoint ranges. Verify the
   end and owner before accepting. A start byte by itself
   cannot select a producer.
2. On the compiler walk, follow each consumed place back to
   its definition. It must still hold the value of the selected
   producer. For an argument to a list or call this is the
   temporary for that ordinal and consumer. A Save has its own
   source. Each close, including any intervening scope end,
   still owes its actions in order.
3. For a formatter follow the tuple field to its generated
   shared address, then the source of that address. A surviving
   expression in the template has its own links. A compiler
   literal load for a promotion must feed precisely that
   address and the promoted body's final value must supply
   this operand. At the address, confirm the live source on
   the visit. The occurrence of an earlier load somewhere
   nearby is insufficient.
4. In the drawing a private owner has a producing event. Lend
   names that event. Its closing also names the producer.
   Use that pair to recover the date and leg. A copied reference
   out of an element names the result of Index in its input.
   Follow that use to the particular recipient and optional
   slice conversion. A borrower of the element itself has a
   different edge. It cannot pass for the copy.

## How could a substitution be detected?

The reader takes operands in typed evaluation order, including
the selected leaf and the enclosing destination. At an address
it requires the supplying call or construction and a unique
loan of **that** result. At a subscript it requires the exact
use of the supplied address, the typed transfer and the check
against the carrier at the corresponding instruction. A
compiler instruction that defines no named binding still needs
its own receipt. This gives the reader the inverse edge without
consulting the layout table. In addition, every display link,
date and leg must be paid on the advertised visits. Changing
both histories together cannot turn a second use into a first.

There are still order checks. A use has to follow the particular
definition. Reusing the place in between invalidates the earlier
definition. The primitive operations attached to a *single*
instruction have their fixed order. Packing two related signs
onto the same track can require an uninterrupted interval.
These checks have different jobs. Packing cannot identify the
recipient of a value.

[Choosing a title](84/passing_a_title.rs) gives a useful
counterexample. The first reading of the copy rule would
have left `choose_from_two_lists` without a page. I assumed
that a copy into a named MIR local had to be a direct
initializer. The selected arm can compute the reference and
deliver it to a name at **the same instruction**. Identify
the read by the incoming address at that instruction. For a
direct installation require the destination too. For a
computed operand check the named installation separately,
including when there is no time between them.

## Two controls on the installed page

In [taking](everyday/taking.rs) and [method_limits](methods/method_limits.rs)
a use after the move must fail. On `card.send()` the page cites the
receiver `card`. Rust rejects the inserted use with E0382. Its
secondary label covers `send()`, even after putting braces around
`card`. Require that precise method span and the precise receiver
from the parsed program. Rust can also label a later method on the
*recipient* of a move. In that case keep the earlier check that puts
braces around the original operand and checks both uses again.

In [common_input](75/common_input.rs) the change on line 11
conflicts with a borrow of `b` on line 9 on one visit. On another,
the first conflicting borrow was on line 8. Line 9 still borrows
`b` on both visits. The page cites line 9 then line 8. An inserted
read of `title` fails. Rust can report just one of these sites.
On each visit follow the linked issues in order from its first
conflict. Require that first link for every visit in the group.
Require every printed link to have a visit witnessing it in that
order. A link paid by another visit can occur earlier in the merged
list. An exchange of consecutive arguments on one visit still fails.
The separate insertions must continue to establish every pair.

## Where to look

* [Selected arguments](../src/steps/replay/outline/inputs.rs)
  already keep the call or array store and the ordinal. I found
  no need to change that test after the join. The private
  [list expansion](../src/steps/vectors/instructions.rs) recognises
  the checked allocation and forwarding operations in their own
  expansion context.
* [Format instructions](../src/steps/formatting/instructions.rs)
  now recover each address from the local in the tuple. Generated
  construction of the tuple and packaging its records form a
  checked suffix. The ordinary instruction walk accounts for
  everything between fields. The [address check](../src/steps/replay/loans/format/fields.rs)
  requires the exact reserve point even in an instruction with
  no mark. The HIR [temporary check](../src/steps/audit/listing/fields/temporaries.rs)
  has the written product, its consumer and the compiler scope.
* At a [promoted load](../src/steps/lowered/constants.rs), count
  the two occurrences of the local and check the dereference of
  that particular pointer. In the [promoted body](../src/steps/arithmetic/promoted.rs)
  the projection of a checked arithmetic result and the final
  address are fixed instructions. They have no user body or scope
  close between them. A promoted calculation expands to its own
  ordered list of operations at the address.
* The [element receipt](../src/steps/audit/contract/references.rs)
  uses the reference result's recipient. The [instruction witness](../src/steps/audit/witnesses/holders.rs)
  locates the pointer and the unique event at its use date.

In [the examples](84/waiting_for_a_number.rs) try interchanging
the two clone loans in `a_temporary_before_a_number`, or letting
both copies in `two_copies` take the first address. Alter both
histories. Replay and the independent operand checks reject both
changes. Over one visit through `three_constants`, each promoted
sum has the same type and value.
