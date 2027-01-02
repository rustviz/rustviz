# Does the text contain this word?

```rust
let present = text.contains(&query);
if present && !query.is_empty() {
    text.clear();
}
```

With two mutable Strings the search borrows text as a string
slice. Rust passes an address of query to the pattern parameter.
It need not turn the second argument into another slice. On
the pinned compiler this call instantiates the method with
`&String`. The answer is a bool with no lifetime. It cannot
keep either address. The next operation in this example has
its own reason to borrow query.

## One signature

Use the resolved inherent method on str. For a search, verify
the two inputs and the bool result at this instantiation. The
first input has the bound lifetime of a shared reference to
str. The pattern type occurs once, in the second position.
Neither the receiver nor the pattern shares a declared lifetime
with the answer. Thus the existing account of independent
arguments, including the separate lifetimes of an existing
reference and a borrow of its slot, applies unchanged. The same
rule covers contains, starts_with and ends_with. The call can
be written with a dot or with both inputs in parentheses.

The two reads of the signature are distinct. Start from the
compiler's adjusted written arguments and the chosen pattern
type. In MIR check the definition and the instantiated formal
types against the actual operands. Continue to require the
existing evidence for the creation, conversion and final use
of each reference and for the actual position of every input.
An identically named method cannot acquire these premises
from its spelling. A predicate closure has effects of its own
and requires the separate language for closures.

## Added uses

Rustc accepts reading text while computing the pattern.
It rejects changing text there with E0502 and moving text
with E0505. It accepts changing query in the same place
before taking its address. Both can change once the search
has returned, even with a later use of present. Each statement
is subject to other readers of the same variables.

I tried the parameter forms before changing the plugin.
Rustc accepts a char, a string slice, an address of a String,
an address of a string slice and a slice of chars. It rejects
an owned String, an address of an address of a String, and
an address of a char with E0277. These observations concern
the current standard library. The drawing must check the
signature for the program at hand.
