# 60 · What is left in the struct?

In [the first example](60/letters.rs), follow `p.note` into `n`.
The line of `p` changes to dashes even though the other String is
still there. Above `let q = r;`, replacing `p.note` works. Replacing
`p` would invalidate the pointer needed by `r`. Below that line
either replacement works. At the brace Rust drops `n`, then
`p.name`. The earlier move accounts for `p.note`.

## Which functions?

Keep the [compiler and file premises](1-membership.md) including
the ordinary, unexpanded listing and the pinned Linux dev check,
edition 2024. One safe, synchronous, nongeneric free function with
an implicit unit result. One by-value parameter, optionally mutable.
Its type is a local named struct in the same module, with two named
fields of the standard String type, no attributes and no destructor
of its own. Names are examples. Use fresh immutable locals in a flat
sequence of zero or more of the following lets, with no annotations
or adjustments.

* `let n = p.name;` takes either field.
* `let r = &p.name;` lends either field.
* `let Letter { name, .. } = p;` takes one field by shorthand.
* `let q = r;` copies any of these references, including a copy.

Opening depends on the signature and the **entire** body. An empty
body qualifies even if [whole values](13-wholes.md) could draw it.
A different body still gets the earlier lessons' decisions. A
missing comparison on a member is a finding. Keep the row and size
limits. Count one input on the parameter row and each transfer once
on the row where the projection or scrutinee is ready. Also bound
expanded places including roots × (4 × possible breaks + 1) ×
(operations and MIR locations + 1) by 1,200,000. Count before
materializing the answers. As before, assume representable output,
ordinary fonts and enough space to produce the page.

## Where one name used to mean one value

| Earlier invariant | Where it is used | What replaces it here |
| --- | --- | --- |
| One local is a place | `written::Place`, `Reader::local`, `bind`, `replay/outline`, `lowered::place` and `lowered/borrowing` | A declaration and a typed path. Keep the base, selector and destination occurrences separately, including two roles on one shorthand token. |
| One installation, state and loss are enough for the current occupant | `history::{State,Action,Cause}`, `History::supplied`, `values::Frame` read, install and destroy, `replay::Machine` | An installation supplies distinct occurrences indexed by field in declaration order. Each occurrence stays in its field or travels to its own new binding. A loss retains the taking occurrence. |
| There is one initialization bit and one next use per slot | `replay/places::Census` refuses children, `values` answers, `replay/questions` and `replay/control` | Distinguish presence from fullness. Keep the first comparable demand and each missing path. Even two child losses leave the parent present. |
| All outstanding loans on a slot block the same edits | `values/carriers`, `history::{Loan,Holder}`, `replay/loans` | A separate issue at an exact path, with its own copy tree, last demand and first conflict. The same field can have two loans. A sibling is disjoint. |
| One scheduled drop survives zero or one time at the same place | `replay/runtime::drops`, `page/model::Dot`, `page/branch`, `audit/contract` and `audit/marks/branch/family` | One close per binding owns an **ordered list** of remaining occurrences. The triangle asks whether that list is nonempty. |

The branch readers keep their old domain. A separate representation
for this class makes it unnecessary to teach every consumer of a
whole-slot event what a partially moved slot might mean.

## A · Ownership and time

Enumerate fields from the declaration, including unmentioned ones.
A child is identified by its parent and declaration index. Its type
and name must agree with the resolved selector. Do not enumerate
children by MoveData. A field only borrowed may have no move path.

Initially every leaf is in the parameter. Taking one requires its
presence and transfers its occurrence to a fresh owner, retaining
the move as the cause of the hole. Borrowing and copying a pointer
leave this partition alone. Induction gives exactly one position
for each String. The root stays present. It is full precisely when
all its leaves are there. A lost leaf cannot absorb its sibling's
history. No instruction here refills a hole.

Compare with the checking MIR. The parameter enters full. For a
simple let expect StorageLive, the assignment (projected Move,
projected shared Ref or pointer Copy), then FakeRead(ForLet).
A pattern mentions its base, enters storage and takes the selected
field. The mention requires no whole read. The MIR span of that
take can point back to the binding. Charge it at completion of the
scrutinee. Compare debug roots, binding mode, projected types and
operations. Check the ordinary path, with cleanup separate, and
compare rustc's initialization analyses on the real graph. The
nearest tracked ancestor supplies its **own** missing bit to an
untracked child. Every independent move creates a path. Fullness
also asks about descendants. Storage end and a scheduled drop can
set missing even if no runtime destruction survives.

## B and C · One inserted line, leaving the suffix intact

At the [physical breaks](2-values.md) ask about each in-scope
variable and **each** field. Use a fresh name, an independent
right-hand side of the exact type and sufficient lifetime, and set
lints aside. A read here is a short shared borrow. Let H mean the
field remains, M the binding is mutable, W a current holder is
copied later, D a later take or borrow of this field. Keep the
actual witnesses, including the **first** such D.

| Insertion for a field x | Accepted exactly when |
| --- | --- |
| `let z = &x;` | H |
| `let z = &mut x;` | H and M and no W |
| `let z = x;` | H and no W and no D |
| `x = fresh();` | M and no W |

For the whole parameter take the conjunction down each column of
answers. Each local is fixed. The String locals allow the shared
borrow and take. The reference locals allow the shared borrow and
copy exactly while their field remains. A dead loan and an unusable
reference are different facts.

Why this suffices for a source edit follows by induction on the
unchanged suffix. An inserted take creates exactly one new hole.
The first comparable demand fails, even an earlier borrow followed
by a later move. Disjoint operations commute and a drop can vanish.
A store needs its proper parents present. A full independent
replacement adds no missing path or lifetime requirement. The
short borrows expire before the next statement. Resolution,
types, modes and the order of the old constraints cannot change in
these let forms. A new use of a reference extends the original loan
through all intervening instructions. Only a take of its field can
have invalidated it here. Repairs are questions only.

Follow actual suppliers backwards. A copy has exactly one earlier
source. It preserves the issue and the borrowed occurrence. There
is no escape, waiting operand or second installation. Thus a live
loan crossing a break needs some **current** holder read after it,
and each such use must keep it live. At finer resolution include
the compiler's inspection of the receiving binding. Even an unused
reference lasts through that inspection. Compare with rustc's
Borrows before and after primary effects, the issue sites and
regions, actual uses and invalidations. An end identifies just one
issue. Other borrows of the same field can outlast it.

## Destruction

Close locals in reverse binding order, then the parameter. Within
a product visit its remaining glue-bearing leaves in declaration
order. This consumes every remaining occurrence once by the
partition above. Compare with the actual ordinary successors after
drop elaboration. A whole Drop of an intact product covers both
fields in declaration order. A split Drop covers its own subtree.
A missing leaf has its own move path in the glue-filtered pass too.
There is one visit and no conditional flag here. Keep the cause,
binding, order and original occurrence, even when no field survives.
A single filled triangle means at least one destruction at this
close. No triangle means an empty list.

## D to F · What a student can read back

Ask before placing marks. One column per binding. A field name on
the arrow and its linked selector identify the subtree. At a move
say what remains on the dot too, since even a single-line function
owes that fact. Dashes on the parent concern the whole. Each gap
answers all four edits including assignment and gives the reasons.
The closing hover enumerates the drops and dates earlier losses.
Keep effects on a common row in order, including local drops above
the parameter's. Reserve room between adjacent columns for the
label. Make every explanation reachable, including a long one.

The publication check needs the compiler and selected text again.
Read the declaration, operands, demand, conflicts, ordinary drops
and eligible breaks afresh. Two equal histories are claims. Check
the actual sentences and links and the visible paths, labels,
directions, dot order, triangles, strokes and hit regions in the
two serialized panels. A sibling absent from both histories, a
permutation of equal-typed fields or a reversed expansion of one
whole Drop must still fail.

With this key, start at the incoming parameter. Each labelled move
takes exactly one remaining occurrence to its named destination.
Each dashed start opens one issue and each copy extends one known
tree. The dashed return from the last holder closes that issue.
Follow the ordered closes, consuming their lists once. Induction
forces each subsequent state and the gap answers can be read at
their own cuts. The argument assumes the compiler interfaces and
passes, source map and tokenizer of the pin and the delivery
premises of [step 5](5-delivery.md). Trying edits and reading pages
in a browser test these premises on examples.
