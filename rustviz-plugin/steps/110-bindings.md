# 110 · What supplies a name in a pattern?

In [rename](110/catalogue.rs) the first name in the pattern receives
the **second** field. The first field stays in the record. Its
address goes to `label`. After a write through that address we can
put the text back and give away the whole entry.

In `keep` three references start at the same spelling of `book`.
They are issued in the order `title`, `text`, `entry`. The third
reference has no use in the rest of the program. It can end before
either of the others. In `cite` there is not even a field to
distinguish the two issues.

## Rule

Extend [100](100-fields.md) at ordinary local `let` statements
with a subject that is a local place, possibly grouped, without
expression adjustments. Keep the existing rule for one ordinary
variable. Use the following further patterns.

* A binding, possibly with an inner pattern after `@`. Use its
  effective binding mode. Include `mut`, `ref` and `ref mut`.
* A struct with named or numbered fields, a tuple struct or a
  tuple. Recur at the indicated components, counting a rest
  from the other end for a suffix.
* A wildcard. A leading underscore on an identifier still
  introduces a binding.
* One built-in dereference at the base, explicit or by a pattern
  adjustment, retaining the earlier restrictions on references.
  Copying a value through a pointer and taking a reference are
  different operations.

As before require typed Rust 2024 with real source occurrences.
The paths and effective types, including the types given to the
new names, have to belong to the field, value and reference rules
already in force. There is no additional expression supply or
method adjustment implicit in this rule. In particular recognition
of a pattern does not license an otherwise unsupported use of
one of its names. No pattern here makes a choice. The old
choices may enclose or follow the declaration.

Here are the additions to A through F. Assume the previous
compiler, delivery, lifetime and normal-completion hypotheses.
Use the irrefutable-place lowering in `rustc_mir_build` at the pin.
In particular distinguish the general pattern case from the
fast path assigning the initializer to a single local.

## A · Reserve, supply, expose

For a subject `p` carry a path, its type and the presence of the
leading dereference. Reserve each new local at its identifier,
in lexical order. Select the subject **before** exposing any of
the new locals. In `by_name` the `book` on the right is the
parameter, and `book` in `send(book)` is the String.

For each pattern make a list of pairs of a supply and a new
local. A wildcard and the omitted components of a rest contribute
the empty list. Products concatenate in pattern order. Dereferencing
changes the place. At a name first concatenate its inner list,
then append the pair for the name itself.

For a by-value binding use the old move or copy at the selected
place, including the old load for a copy through a reference.
For a by-reference binding use the old address operation with
its selected mutability. A shared projection through a shared
reference keeps its provenance by `Share`. Where the instruction
creates an issue, the supply carries that issue. In both cases
write the result to its own new local immediately. Keep the
path and receiving identifier on the supply. The source name
still gives its spelling and date. No other operation intervenes
between this supply and receipt.

Induct on the pattern. At a product the induction hypothesis
applies successively to the projections of the one original
place in the state left by earlier projections. Two siblings
need not be movable at the same later point. At `@` the place of
the final operation is the original one, possibly already borrowed
by the inner list. The hypothesis of a well-typed program matters
here. There is no implicit premise that all overlaps are disjoint.
This is the order of collecting bindings of a single candidate
and executing `bind_pattern` without a guard. A `PlaceMention`
identifies the subject. There is no inspection of a newly filled
local just because it acquired a value. If the list is empty there
is one standalone mention under the rule of [33](33-mentions.md).
In particular a name-free product does not copy the product.

Activate the whole set for lookup after the declaration. End
storage in reverse order of installation in this scope. On every
prefix the state of each original place and every receipt thus
agrees with repeated application of the previous transitions.
This also proves the account of replacement and the retained
drops, including destruction of the remaining part of a record.
No extra drop or temporary for the subject has been introduced.

## B and C · Questions and addresses

There is no legal insertion between the pairs of this list.
Before the declaration all demands on the old places are those
of the concatenation. After it the new names are active in
source order. A spelling hidden by one of them can still have
a balance of fields, a live loan and an eventual payment.
The first revision gives the installation order for the latter
payment. It cannot be used to choose which of the spellings an
edit denotes.

Induct backwards over the pairs using the existing demand and
transfer rules. Each new local has just one incoming operation.
Substitution of that operation gives exactly the old sources and
their projected addresses needed before it. The issuer through
a mutable input is related to its parent even at a part without
a written dot. For a shared copy no additional issue is inferred.
A region of a mention has the validity demand of 33 even where
no value is read. On a join the same equations run on the old
set of visits. No new edges or repeated positions were added.
Thus for the old edits on all the new and surviving places,
the permission and the witness properties follow from the old
ones by composition. Distinct issues can have equal start
and end lines. Use the identity of the receiving token for an
implicit operation wherever comparison crosses visits.

## D · Two independent readings

The instruction reader indexes declarations by their binding
spans, retrieves the subject from the declaration, and checks
the source local of the mention. Require the assignment to the
corresponding MIR local at the binding, including the prefix
of `x @ p` ending at `x`. Read the actual projection, through
access, value type and transfer from the instruction. The
written projection is not an input to this reading. Consume
the mention once for the whole list and one assignment per
name, with no unpaid entries on the selected way. Establish
the scope order from the first revisions of the locals. The
induction in A supplies the required instructions and explains
their order. The old checks still read the loans, storage and
actual drops.

The publication check also enumerates the typed patterns of
this visit. Work from a declaration token to its receipt and
then to the supplying operation. Re-resolve the root, step
through the actual components of the type, checking field
names against definitions, and recover a suffix of a tuple by
subtraction from its width. Check the effective binding mode,
type, date, access and path at that operation. Require distinct
operations, account also for a mention without an installation,
and check all remaining selections against written expressions.
This prevents agreement on an exchanged receiver, an unpaid
component or a field inferred from the order of columns.

## E and F · What the student can recover

An implicit transfer has the ordinary endpoints. Follow the
links to the subject and to the identifier in the pattern. The
second link identifies both the operation and the destination.
A selection on a collapsed column still gives the full selected
name on the mark. Apply the grouping test to the same balance
and answers as for a dotted access. An opened field's heading
can therefore point into the pattern. No binding is drawn for
an omitted component. An empty list gives the visible mention.
Apply the usual close and replacement rules to every new name,
including one with no later use.

For every payment retain the original issuing operation. For
a refusal retain separately the selector of that issue and
the operation of the conflicting access. One source range gets
one number in a tooltip. The same number can play several roles
in a reason. In a heading the identifying selector may itself
be the new shadowing name. These conventions give a unique
reading even when the subject and two receipts are all on
one line. Restrict to a visit and read the marks in order.
The identified transfers recover exactly the list in A. Their
receivers recover the lexical order independently. The remaining
questions, charges and reading back reduce to 100. Each supply
is charged at the subject before layout, and a bare mention
costs one occurrence. All previous limits still apply.
