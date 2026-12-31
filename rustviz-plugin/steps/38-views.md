# Which String does the slice come from?

In [saved_string](38/saved_string.rs) follow p into two calls.
Both take a copy of p. A use of either result keeps text borrowed.
In read_again the caller supplies the reference. Even while kept
is live, Rust allows `let q = &mut p;` at line 15.

## Resolve the operation

**Both spellings must resolve to the standard method.**
In [slice_origins](38/slice_origins.rs) a and b have type `&str`
and require the same two caller loans. Only a has the guarantee
of a view into the String behind p. The free function returns
a literal.

The [source walk](../src/steps/written/borrowing.rs) looks up the
method by receiver type. For a [path](../src/steps/written.rs)
resolve the function item. In each case require the external
`string_as_str` item, a single shared input and a shared str output.
The [instruction walk](../src/steps/lowered/borrowing.rs) obtains
the definition from the function operand. It checks the inherent
impl on String, the input and output types and their common bound
region. See [the standard implementation](32-slices.md) for the
additional fact about the contents.

## Find the receiver

**A receiver has one supplying binding.** In
[written_slice](38/written_slice.rs) compare lines 7 and 8 with
the two copies in saved_string. The source rules admit a shared
address of a whole String or a read of a whole `&String`. The
address can be implicit in a method call. On a shared reference
the only permitted adjustment is a built-in dereference followed
by a shared borrow of the same type of referent.

1. The address of s creates a loan of s. The input arrow is
   dashed. In `String::as_str(&s)` the compiler can also reborrow
   the temporary reference. In `(&s).as_str()` the receiver itself
   contains the address. The [lexical outline](../src/steps/replay/outline.rs)
   counts the address once in each case.
2. For `p.as_str()` and `String::as_str(p)` on a shared pointer
   the input arrow is solid. A shared reborrow through p reads the
   pointer. It imposes no later access to the storage of p.

The lowered rule requires a private receiver local filled by a
borrow instruction. For a direct borrow the source is named. At
each private reborrow the [carrier check](../src/steps/replay/loans.rs)
follows the dereference of a shared reference, the source local
and both region edges. This step preserves the source obligation.
[Replay](../src/steps/replay/mod.rs) recovers the binding at the
head of this chain and checks its type and operation. A fresh
borrow contributes its issue. A saved read contributes the issues
of the reaching definition, possibly none for a parameter.
The [application](../src/steps/replay/loans/calls.rs) requires both
edges at the call, from this operand to the formal and on to the
result. The result thus needs exactly those issues.

## Read the two claims separately

**The binding determines the contents sentence and the issues
determine the owner list.** The [page reader](../src/steps/audit/contract/results.rs)
checks the binding, operation and complete issue set before
accepting either description. The [library test](../../rustviz-lib/tests/common/page.rs)
finds the actual input arrow using the call identity, the source
label, type and linked text. The [altered drawings](../src/steps/audit/tests.rs)
name just one of two owners or exchange the method and the free
function. The [edits](slices.rs) check both owners and the
independent availability of the pointer.

In [slice_forward](38/slice_forward.rs), see needs the slice during
a push reservation. The last shared use ends on return from see.
Activation follows. This rule excludes unnamed String owners and
views through mutable pointers.
