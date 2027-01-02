# What the print borrows

Compare three first arguments. A later argument can be a block,
so the page has to tell the truth about the cut after each.

```rust
println!("{} {}", name.len() + 1, { name.clear(); 0 });
println!("{} {}", name.trim(), { name.clear(); 0 });
println!("{} {}", first(&red, &blue), { blue.clear(); 0 });
```

Use a mutable String for name, and give first the signature
`fn first<'a>(title: &'a String, other: &String) -> &'a String`.
The first and third programs should compile. The middle one
should fail at the clear, with a loan whose use lasts through
the print. With both inputs and the output sharing a lifetime
the third should fail too. The relation of the signature and
the actual positions decides the answer.

## The source

The machinery of [12-formatting](12-formatting.md) verifies
the generated tuple of addresses, the records referring to it
and the sink. Look through the address added by the expansion
at the expression written by the author. It is a separate
input, even if a named placeholder refers to that input twice.
Only ordinary written operations in it contribute to the source
bounds and visit family. No generated control can supply a
branch or an explanation for leaving out a function.

If the input produces a fresh value, it has a destination
before any subsequent argument starts. Apply the ordinary
argument rules at that destination. A sum lends a private
number. A number from an ordinary call lends precisely such a
number. In particular a choice supplying an argument of the
call is still a choice supplying that argument. The surrounding
format invocation cannot turn the inner call into an arithmetic
operator. An actual arithmetic input has its own restrictions.
The independent refusal check must see the same written
occurrences all the way out to this input boundary, even when
the application cannot be shown.

## The address

A value and a place cannot use the same shortcut. Three
different origins can feed the same tuple field.

* A variable has a named address. The loan of its slot and
  the debts of its contents last to the print, even for a
  number and even in a captured argument.
* An ordinary computed result has private storage. Check
  its actual definition and the borrow of precisely that
  local in the expansion. A private number carries no local
  lifetimes. The loans needed for computing it end at their
  own last use. A returned reference, in contrast, requires
  exactly the input positions selected by its declaration,
  including ties between lifetimes. Its private address may
  be omitted from the display only if the transfer into the
  print and the obligations through that transfer remain
  visible. A temporary owner needing a destructor remains
  subject to the existing temporary rules.
* A place such as `books[0]` gives the address of its element.
  Check the reborrow through the private index address.
  Whether the element is Copy is irrelevant here. With
  `Vec<&String>`, taking the reference out as in
  [84-passing-a-title](84-passing-a-title.md) would give
  the wrong answer. The outer position now goes to the print.
  Each inner position still contributes its own obligations.

## What can be checked

On every normal visit the actual producer, its destination,
the tuple field, the formatter using the field and the sink
have to line up. No field can replace its neighbour, including
another occurrence of the same expression. Only the reached
arm can fill the place. A common use past the join is still
one use, on the union of its incoming visits. Use the normal
arm and conversion evidence for that call. Never search for
a second definition of either boundary inside formatting.

Read the public links back to the actual expression, its
producer and the enclosing print. For an address transfer
require both ends and the ordinary release at the last use,
including on a path with no later use of its owner. For a
calculation check the operand occurrences and their dates.
Do not let an earlier argument stand for a later one. Test
the resulting claims by compiler edits inside later arguments,
in the body after printing, and alongside the independent
compiler evidence for events without an editable position.

## First check, calls and sums

The existing proof of ordinary printed results covers the
calls in [printing_calls](84/printing_calls.rs) and the
sums in [printing_sums](84/printing_sums.rs). The change
for this part is the input position. The invocation has a
destination for each value. Requiring that the producer itself
sit in the arithmetic operand position gave the wrong refusal
at `page_number` and the reader could find no evidence of
that refusal. The new examples include a match, a choice as
the second input, several calls in one print, multiline sums,
a repeated placeholder, a move and a temporary owner.
The place and reference cases above describe what a further
extension must prove. An integer sum with two literal operands
can also be promoted and needs independent evidence of its
storage.

## Returning an address

In [printing_a_title](84/printing_a_title.rs) the arrows
for `first_only` name red as the book kept until printing.
Both books stay borrowed in `both_names`. Their signature
positions supply the answer just as for a call in any other
position. A written `&name` supplies its own borrow. For
`&name[..]` the compiler reborrows the result of Index.
Check the actual call destination through that reborrow.
The printed address is a further borrow of the private slot.
Deleting that issue loses part of the compiler evidence.

The line `println!("{}", books[0])` lacks that last borrow.
The format tuple itself contains the reborrow through the
Index result. Require a one-to-one correspondence with the
definition, the projected place and the field's lifetime
positions. There must be no new loan on a private slot at that
instruction. Each reborrow still has to connect all the input
lifetimes to the field, through its actual constraints. This
distinguishes the two cases even when the public arrow and
its date agree.
