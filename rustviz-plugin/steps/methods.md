# Methods that borrow their receiver

## The page before the rule

Read [restart](methods/clear.rs) from the top. A hand drawing has
columns for `text`, `s`, `old` and `n`. There are two different
answers to “Does the older borrow last until `clear`?”

| Line | Marks, in order | What remains at the next break |
|---|---|---|
| 1 | Thick elbow into text from the caller | text owns the String |
| 2 | Thick dashed arrow from text to s | s can read or write through its pointer. text is unavailable |
| 3 | Thin dashed arrow from s to old | old can read. Writing through s would conflict with the use on line 4 |
| 4 | Copy old into len. Thin dashed arrow back to s. Copy the number into n | Writing through s is possible again. Reading old is also possible |
| 5 | Thick dashed arrow from s to clear. Thick dashed arrow back to text | An extra use of old would now fail. text is available |
| 6 | Thin elbow from n to the caller | No further statement |
| 7 | Close the four columns. Only text has a triangle | |

The outgoing arrow on line 5 includes the end of the short
reborrow of `*s`. The arrow back ends the **parent** loan of text.
In `again`, line 20 does the same reborrow but `reserve` still
needs s. The parent arrow must wait. In `direct` there is no
parent loan. With no other argument to `clear` there is no use
that could keep a conflicting shared loan of its receiver alive
between reservation and activation. Keeping the *variable* in
scope is quite different. Insert `let _ = &old;` on either side
of the call in each function. Only the insertion before it works.

## Which calls?

Replace the method cases of [19](19-pointers.md). All other
conditions, including the straight normal path and size limits,
stay in force. A method call qualifies by its **resolved
interface**. Neither the name nor the body of the method supplies
a transfer rule.

1. Use a receiver place of [19](19-pointers.md), including a
   written address of such a place. Require exactly rustc's
   autoref on the value, or one built-in reference dereference
   and that autoref. The referent stays T throughout the adjustment.
   The adjusted receiver is `&T` or `&mut T`. In the second case
   require a two-phase borrow. A written `&mut` inside the receiver
   still takes effect immediately.
2. The selected item is an ordinary safe Rust method with that T
   as `Self`. Allow a type instance of an inherent impl or a trait
   instantiated just at `Self`. No written generic arguments on the
   method and no method type, const or early lifetime parameters.
   Const methods can be called at run time.
   Keep the usual restrictions on the written call and its arguments.
3. Substitute those parameters in the declared signature. Require
   exact input types at the adjusted operands, including argument
   zero, apart from the outer reference regions. Each reference
   input must have its **own** lifetime bound by the signature.
   These are all its bound variables. Each argument is already an
   admitted value or a single reference as in [16](16-exclusive.md),
   including shared `&str`. The result is exactly the admitted
   ground type of the expression. No normalization of an unknown
   projection is needed to make the comparison succeed.

In [resolution](methods/resolution.rs) exactly the same String
type and spelling `s.clear()` give a mutable loan in `erase` and a
shared loan in `measure`. In the latter scope the trait's
`&String` candidate precedes the inherent `&mut String` one.
Both calls qualify on their own signatures. In [interfaces](methods/interfaces.rs)
even a method named `len` can require mutable access.
The [value receiver rule](everyday.md) adds a method taking a closed
`self` by value. A method taking `self` with `Self` itself a pointer
stays outside, even if method lookup can borrow a value to supply it.
A conversion from String to `str` via `Deref` is outside. A call
on an existing `&str` needs no such conversion. Checking a method
call does not admit the definition of an impl item for drawing.
[Examples at the boundary](methods/method_limits.rs) include the
by-value method on `&Card`, an option containing a pointer, a
hidden static field and two references tied to a single input lifetime.

## A · The caller's state

After adjustment the call has the interface

```text
for<'a0, ..., 'ak> fn(&'a0 [mut] T, A1, ..., An) -> U
```

where every other reference consumes a different remaining binder
and each pointee is closed. Erasing lifetimes before this test
would identify a tied input, a static input and two independent
inputs. No test on the result alone would separate them.

Apply the [whole type induction](13-wholes.md) at U, including
every field of every local variant and the contents of the admitted
library constructors. It excludes a reference at any depth, even
a static one, as well as unknown carriers. For example,
`Option<String>` qualifies, `Option<&String>` does not. Opaque
results, raw pointers and an associated type still requiring
projection cannot pass by looking like their eventual values.

Treat the receiver as the first saved operand. Forming a place
through a pointer does not load the pointee. A shared base can
supply a copy with the same origin. At a mutable base use the exact
reborrow path. A method may consume its other inputs, change any
mutably borrowed contents, or fail to return. On the normal edge
each named owner lent to the call is still initialized. There is
no claim about a length, an allocation, the variant of an option
or destruction inside the method. Count a mutable grant as a
possible content change even for an empty implementation. Apply
the [calculation test](16-exclusive.md) to any earlier silent read.
In `previous` the first operand silently reads x, then `increase`
can change it before the sum is delivered. In `current` the read
comes afterwards. In `argument` the pointer read has its own star.

## C · Who still needs an address?

Fix one reference operand. Its private address must reach this
position at this call. A built-in reborrow requires the region
of its supplier along the entire demand. A shared supplier may
itself still have a later use. For `&mut T`, invariance adds no
lifetime within T. Substitution for the impl or trait introduces
no lifetime tied to an input, and each bound input occurs just
once. At this call the constraint from the saved address therefore
terminates at its own fresh leaf. There is no path back from U,
another input or a bound on an early parameter. This is precisely
the [argument lemma](11-calls.md). Applying it once per operand
makes the demand of the call end on return. Other live carriers
of an ancestor still count. In `restart` the address for `len`
requires both loans on line 4. Only the parent is required on
entry to line 5.

## B · What edits are possible?

Keep the distinction of [16](16-exclusive.md) between reservation
and activation. After saving a receiver, the remaining operands
are evaluated while its reservation permits a shared read. The
call requires exclusive access only at activation. An earlier
shared loan of this place must have ended by then. This explains
both `v.push(v.len())` and `v.truncate(old.len())` when old
borrows v. A written `(&mut v)` has already excluded that read,
even though the final adjustment can reserve through the
temporary.

The kind of the final input alone cannot answer the edit question.
In [two_inputs](methods/interfaces.rs), `record` takes `&self`.
At line 49 the caller first takes `&mut *item`, then passes a
shared reborrow of it. The latter needs the former through the
call. An extra use of view just above line 50 would require its
shared loan across the written `&mut`. The other input, entries,
has an implicit mutable reborrow. It is still waiting at the same
break. Even just after `old.len()` another read of old fits before
activation. After line 52 neither older reader can be used.

At a break, prolonging an earlier pointer requires following its
whole supplier path to the proposed use. The first conflicting
access on any such path rules the use out. In `restart` an extra
read of old before line 5 could still be the last one. After
line 5 it would require the shared loan through activation.
Conversely the parent loan is required by that very reborrow.
The direct owner cannot be used during the call. The edits are
separate experiments. Keep all the existing tests on visibility,
initialization, mutable bindings and later demand.

## D1 · Two readings

The typed reader obtains the selected item and substitutions at
the method expression. It compares the instantiated interface
with the adjusted operand types and result, decodes the ordered
adjustments and reads the receiver before the written arguments.
Induct on the argument prefix. Each step extends the history by
the ordinary operand rule and saves its result. The matching
call completes at its own closing parenthesis. Delivery can still
wait for a block close.

The instruction reader starts with the `FnDef` of the actual
terminator. Check the interface against the destination and the
ordered operands. Require a move of a fresh private receiver
produced by `Ref`, with the right place, mode and pointee. A
written address can supply the private base of that `Ref`.
For every ordinary call, compare the definition index and crate of
that `FnDef` with the item rustc selected at the linked occurrence.
A path string alone cannot justify this test. Charge each operand
at its position, require the separate terminal edges, compare all
issued loans and match each reservation with its activation index
in both directions. Two mutable arguments at one terminator can
activate together. Check the complete live sets on both sides of
the instructions and the first invalidations as in [19](19-pointers.md)
and [29](29-conflicts.md). Matching the two histories includes
the events, private paths, saved arguments, releases and result
dispositions. A disagreement on a member is a failure.

## D2, E and F · What reaches the page?

Read the receiver's transfer and the links to the call before
counting its returns. A reference supplied by a shared pointer
can have a copy arrow. A new loan needs the correct width and
subject. The direct grouping of [16](16-exclusive.md) can cover
its own end when no intervening event or break needs a separate
date. It cannot discharge a parent's end as well. A waiting
reservation with earlier readers keeps the explanation and
declaration links of [19](19-pointers.md).

For `v.pop()` on a `Vec<String>`, follow the result as a single
`Option<String>`. Its delivery to a binding, another call or the
caller has the usual whole-value transfer. On discard the
temporary gets a column and a triangle. For `Vec<i32>` the
discarded option still needs the unused result mark, with no
triangle. The `Ticket` case in [pop](methods/pop.rs) is neither
Copy nor in need of destruction. It too needs the unused result
mark. All three outcomes concern the returned option itself.
The `()` result of `clear` can disappear under the ordinary
scalar rule. Its receiver still accounts for the call.

The page reader starts with the consumers and accounts for each
transfer, release, installation and retained destruction once.
The call's linked occurrence distinguishes even identical names.
Recover the public history using the same endpoints, simultaneous
ends and result marks as for a free call. The method rule adds
no kind of mark and forgets no public event in the reduction.
