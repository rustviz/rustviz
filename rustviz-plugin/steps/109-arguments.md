# Which input kept the loan until the call?

In [choose](109/already_saved.rs) `p` is a reference to `b`.
Read the call on its two visits.

| Input | Then | Else |
| --- | --- | --- |
| First | `p` | `p` |
| Second | `&a` | `p` |
| Last use of the borrow of `b` | First | Second |

The second input occupies one compiler temporary. Rust can
write it from either arm. The [whole-body transfer graph](../src/steps/replay/loans/relations.rs)
therefore reaches that temporary from **both** loans. If we
assigned every such loan to the second input on every visit
we could not explain how `&a` received a loan of `b`.

## A–C · A reason for this saved input

Keep the same live set. In the [instruction walk](../src/steps/replay/loans/calls.rs)
read the local consumed at this position of this call. Work
within its whole-body set. Attribute an index to this input
when either of these holds.

* It occurs on the trail of the value installed on this
  visit. Follow the actual copies, adjustments and selected
  inputs of earlier calls, including private reborrows.
* It reaches a named supplier of the selected operand by
  the lifetime constraints. That reason can survive a
  change of value in the name. For an unnamed result use
  the incoming positions required by the instantiated
  signature, recursively. In `through_result` the second
  input on the second visit comes through `trim`.

The second rule still takes the **whole** relation for each
of those names. See [the two intervals](68/two_intervals.rs).
It supplies no address by itself. A literal has no local
supplier. A private copy or adjustment preserves the public
supplier. A choice has one such operand per visit, verified
against the [instruction that supplies it](96-arguments.md).
These explain the selected value. The [place itself](119-result-places.md#a-place-can-wait-for-a-later-argument)
can have a lifetime requirement with no such supplier on this
visit. Keep that reason separately. Use it only when the loan
would otherwise go unexplained.

Use the same set when looking for a last operand, a reason
at an insertion, or a saved use across storage death. Every
active loan at the insertion must still be accounted for.
The compiler comparison of membership, kills and final edges
is unchanged. The [source walk](../src/steps/values/choices.rs)
starts with the written suppliers on each visit. The
[page check](../src/steps/audit/witnesses/holders/lifetimes.rs)
traverses the contributing positions and reconstructs the
intervals before comparing every demand and end.

In [show](113/literal_arm.rs) rustc uses the same temporary
for q on two visits and for `"hi"` on the third. The temporary
becomes live inside the insertion before the literal. On
this visit it can supply no address from a local. Its [only definition](../src/steps/replay/loans/definitions.rs)
is private, with literal origin, no operand from a name
and no loans from adjustments. Passing a literal through a
name would record the read of that name as an operand.
The loan of b still needs a witness. The [edit test](page/both.rs)
checks that q supplies it for the second argument and that
moving b becomes legal after the call.

## D–F · Count occurrences before combining visits

During the third argument of `wait`, `b` has one waiting
occurrence on the first visit and two on the second. Both
counts forbid writing `b`. The end is at the same call,
with [one list of links per visit](68-releases.md). The
[return test](page/releases.rs) reads those links. In
`only_later` the first argument changes to `&a`. Now `b` has
no remaining use on the first arm, and only the second
visit returns its loan from the call.

[Change both histories](../src/steps/audit/tests/paths.rs).
Giving the other operand as last use fails even at the right
call. Losing one of the two waiting occurrences fails even
with all the same permissions.
