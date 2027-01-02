# Which operation does this underline belong to?

```rust
fn one(text: &str, ready: bool) {
    let scores = vec![if ready { text.len() } else { 0 }];
    println!("{} {}", scores[0], scores[0] + 1);
}
```

The name text and the expression text.len() start at the
same byte. One supplies the address to len. The other
supplies a number. Each printed expression starts at its
own occurrence of scores. The first needs the place up to
the print. In the second, Rust can copy the number out of
that place and the calculation supplies the printed number.

A source interval, even a complete one, does not distinguish
all operations. A conversion, an address and a delivery can
share the same interval. Start from the kind of question.

* Which expression is used as an input? Start at the
  consumer. Each input has an ordinal, a source extent
  and a receiving operand. The replay uses the actual call
  instruction or array store. The checker walks the written
  arguments and the typed aggregate or format tuple.
  Every argument has to be paid once, on each visit.
* Which call? Resolve the complete path, operator or
  bracket pair and the definition. A method's path is the
  method token. The expression's extent includes its
  receiver. Even when the first byte would suffice, use
  both ends of the path to find the call. A separate set
  of complete invocation extents matches expanded macros.
  A stored list input and its later consumer have a common
  macro head. The private array is paid at its own store.
* Which use? A receipt identifies an event on this visit.
  Follow the input to that event. A reborrow and its
  preparation are related by the position or local they
  share, with separate checks for the actual instructions.
  For the places without written names an expression alone
  would not suffice.
* Which answer on the delivered page? The public reader
  parses the source independently. It can pair each printed
  subscript with both brackets, the receiver and the macro.
  A bracket can span several rows. A source name such as
  r can be headed r₁ on the page. Its meaning is the last
  visible declaration of that spelling at this use. A new
  declaration is invisible inside its own initializer and
  a binding in a sibling block is out of scope.

An interval search for containment is a different question.
A clause finding the first token of an explicit argument
must also consume the last token of that argument. A name
supplied by a template is contained in the literal. A
borrower inside a format argument must lie inside that
argument and precede the actual consumer. A search of
this kind must establish both boundaries or use the
result of an exact match before making a claim.

The completion of a general expression at an arm boundary
and the position which owns a conversion are shared rules.
In particular the program with show called on a choice
whose first arm is text.len() reaches a common error in
the base. The page has no drawing for it. Rustc copies
text into len and sends the number to show. The common
repair belongs with the general rule in core 1. There is
no second version of that rule for a vector or a print.

## What remains a position

For a switch the test is the whole operator token or
condition. In the replay the entry in a list of pending
results is a visit number. Neither kind of entry uses the
first letter of its left operand. The original syntax
check on a unique bang still uses its byte. The page
format uses a byte in the identifiers of labels and
columns, such as a bracket sign, a constructor and a
particular switch. A single punctuation token or path
can start at such a byte. A larger operation there is
checked by its own evidence before making that label.
The public position is never permission to use the first
action at that byte as a supplier.

In the first run on [these programs](84/reading_two_scores.rs),
the first arm delivered len to the list correctly. It is
an array store. The first score in number_twice has an
address which lasts through printing. The second score
only needs a copy. Change a link to the other brackets,
leave off the final bang of the two-line call or cite the
wrong declaration of scores. Check the resulting page
without consulting the plugin. A separate test recovers
the first r of two sibling blocks. The original reader
rejected the page because r in the source was labelled
r₁ in the picture. Rustc accepts both blocks with their own
r. Resolve the receiver at its occurrence before comparing
the label with the one in the heading.
