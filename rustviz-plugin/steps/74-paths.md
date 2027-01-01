# 74 · A field of a field

```rust
let street = user.address.street;
let city = &user.address.city;
println!("{}", user.name);
user.address.street = street;
show(city);
use_user(user);
```

In [visit](74/post.rs) there is no read of `user.address`
in the second line. Such a read would need the street. The
borrow of the city therefore works, and so does the later
assignment to the street.

## The rule and its domain

In the five operand positions of [73](73-through-fields.md),
iterate the selection of a named field. There is one local base,
with the same possible built-in dereference. Each step resolves
in the type reached by its predecessors. Require an accessible
field of a local ordinary named struct, its instantiated type,
and no adjustment between steps. Retain the isolated packed
formatting case of [60](60-print-fields.md) at depth one. Keep
the closed types of [13](13-wholes.md) and all the other
conditions of 73. In particular, following a Box or a second
reference is outside. There is no new rule for the caller of
the field reader.

| Parent of the maximal expression | What the reader spends |
|---|---|
| Value, including a receiver by value | One copy or move at the selected place. Through a reference require a copy. |
| Explicit address | One issue with the written kind at that place, or the existing shared pointer rule. |
| Adjusted method receiver | The checked shared issue or reservation at that place. Check the complete adjustment of the receiver. |
| Assignment or built-in update | One destination, also the subject of the load in an update. Through a reference require a mutable pointer. |
| Formatting | The generated address of this particular written operand. Match every identifier with the invocation, including grouped prefixes. |

Thus a proper prefix contributes a projection and a source
token. Only the final place has the parent's role. A number,
packed step, further dereference, temporary or other unnamed
base keeps its [own witness](74/outside_path.rs) for exclusion.
A failing adjustment, type or surrounding expression keeps
the corresponding earlier restriction. The limits below are
local to the function.

## A · Installations, contents and destruction

Use words of declaration indices, ordered lexicographically
with each prefix first. Include the empty word for the binding
and every structurally exposed descendant, even a private or
unmentioned one. A sibling order is declaration order. All the
descendants of a path form an interval. A position in this
enumeration is meaningful only at its own binding. In
[distance](74/district.rs) the two x's have the same field
definition but paths `1.0` and `0.0`. Neither identifies the other.

For an owned place keep an installation receipt or a reason for
absence. The following invariant holds after every transfer.

* A missing node has its entire subtree missing with the same
  cause. An installed node is full iff every child is full.
  An installed node with no complete children can still be
  partial.
* The receipt of each installed node is its last covering
  installation, including its own. Its current contents can be
  newer than this receipt.
* The remaining obligations of an installed tree are precisely
  the full leaves needing destruction, in the order above, each
  with its own receipt. An opaque value is a leaf.

Entry or a whole write installs all nodes. A read needs a full
subtree. A move empties that subtree and makes every proper
ancestor partial without changing its receipt. A store at p
requires installed proper ancestors. Complete the right side
first, then read the old destination for an update. Settle the
old obligations under p, install the entire subtree with the
new receipt, and recompute completeness up to the root. No
incomparable node changes. This proves the first two clauses by
induction. For the third, the exposed record has no destructor
of its own. Its glue visits fields in order and recurses only
where glue is required. Restricting that ordered list to the
survivors gives exactly the stated obligations, including the
empty list. A scheduled drop in checking MIR can still cut off
a borrow even where this list is empty, as in
[restore](74/prefix.rs).

In [other_side](74/refill.rs) assigning to `e.name` pays for
a new first name and the original last name, in that order.
In [redirect](74/atlas.rs), `atlas.south.address` moves before
the old north address is destroyed. Just its city remains
payable. The later write to the south has no old address to
destroy.

For a use through a reference, append the **entire** local path
to the object of the pointer as in 73. Require the pointer
and every necessary earlier grant. An indirect write changes
contents while preserving local installations. The last
possible change to the contents at p is the latest installation,
direct write, indirect write or effective mutable call on a
path comparable with p at this object. A write above p can
replace p. A write below p changes a component. All other paths
are disjoint at the first different index. This also proves the
version rule for the empty word. Calls observe every incoming
version before changing any, and their effective mutable
arguments must still be disjoint.

## B · A statement inserted at a break

Fix one edit under the hypotheses of [19](19-answers.md).
Use the visibility of the binding and of **all** steps. A read
or an address requires a full subtree, sufficient access at
the base and no conflicting live loan. A store needs installed
proper ancestors and write access. Compare paths at each
loan's actual base. Appending a path can only distinguish
siblings. An existing loan of their common ancestor still
covers both. The distinction between replacing a pointer and
writing through it remains that of 73.

For a move of an owned non-Copy p there is also a suffix
condition. Scan forward to the first store covering p or the
end. A use of any comparable path before that store needs
something now missing. A store strictly below p also fails,
even if no later use reads p. Other operations inspect neither
p nor a part made unavailable by this edit. Destruction incurs
only the surviving obligations. If reached, the covering store
restores the same availability everywhere. This proves both
directions, since a use on the right of that store precedes
the repair. Equivalently, propagate a need backwards through
incomparable operations, generating a need on comparable uses
and proper descendant stores and killing it at covering stores.

Compare [last and separate](74/refill.rs). Moving the name
removes its installation. Moving first and last separately
preserves it. In both cases the first name is absent. Only
in the second case can a new first name be supplied directly.

## C · Which grant is still needed?

The chain argument of [73](73-through-fields.md) applies
unchanged to every individual link. At that link the conflicting
places are exactly the prefixes and the extensions of the
issued path. This follows by descending together until a path
ends or two distinct fields separate them. Apply the existing
read, write, reservation and activation conflicts there.
Keep the nearest obstruction on each required route, the
keepers until their actual last uses, and the distinct shallow
question at a reference binding.

For instance, in [route](74/atlas.rs) the street holder depends
on a grant of all the north user. The south city is outside
both grants. An address obtained by selecting a further field
through an existing shared pointer can keep a wider subject
borrowed. Count the actual projection indices, so selecting
three names at the original issue still gives a direct holder.
The page reader instead follows the receipts, looking for a
further selection **after** that issue.

## D · The other readings

The source enumerates children in declaration preorder. The
instruction reader starts from the MIR locals, extends the
paths level by level and sorts them. Check the base, every
projection and its field type, and the written selectors. A
move path in rustc's tree must have the corresponding direct
parent. For an untracked node the nearest tracked ancestor
suffices for its own initialization bit. An independent move
or installation at the node would have required a tracked
path. Check the bits of the descendants separately, since an
initialized ancestor alone does not imply completeness.

Keep the origin of every candidate Drop through elaboration.
A retained instruction pays for its entire subtree. Alternatively
each instruction in its expansion must be on a strict descendant
of that candidate. Expand each instruction to its destructible
leaves and require that the concatenation consumes the exact
ordered debts of A. An empty expansion, a repeated payment,
a reversed pair, a skipped leaf and a full drop over a missing
destructible child all fail. When no payment is due require
the absence of a surviving instruction.

The [page check](../src/steps/audit/listing/fields.rs)
enumerates children from declarations. Collect every maximal
field expression in the typed body, including operands written
inside formatting, and spend all the links back to the binding.
Check the parent role and the actual positions, types, indices,
spelling and visibility. A shared last definition cannot excuse
an exchanged prefix. For each owned node reconstruct, from the
events, the set of proper descendants moved since their last
covering writes. This set is empty precisely at a full installed
node. Check payments separately per leaf, including replacement
cause and receipt. Reconstruct needs by last use of each
installation, and the permission at each node from the issued
paths, the holders and these histories. This derivation requires
no answer from either earlier account.

## E and F · What the student can read back

Keep the grouping of [61](61-places.md). Compare all descendants,
even those without a written mention. Only paths selected as
operands can receive columns. The root token and the ordered
group of selector ranges recover each spelling without turning
a prefix into a separate use. A source link to `page.r#match.café`
in [across](74/labels.rs) includes each name, excluding the
comment. Check the UTF-16 ranges against the finished page.

For a partial or obstructed place, list the maximal missing
subtrees and the maximal readable and movable parts, separately.
For each hole name a possible refill only if the assignment
answer at that very node allows it. A child missing because its
ancestor moved cites that ancestor. A complete surviving record
names its descendants together at destruction. Expansion of
these names recovers the ordered leaf payments, while the
date of a move, keeper or release comes from its own event.
The line check tests each assertion against the corresponding
place. In particular, reading a branch does not imply being
able to move that branch.

Enumeration stops at the first excess of the 4,096-byte
inventory allowance per binding. Each entry pays for the owner,
the complete preceding path, its own name and the existing
allowance for punctuation, raw names and numbering. Written
paths have a separate 512-byte bound on the owner and selectors
joined by dots. Comments and line breaks contribute to neither.
The instruction and page budgets charge the expanded inventory,
answers, demands and object paths. A repeated declaration can
have many paths, but the work of constructing the list is
bounded before visiting the rest of such a tree.
