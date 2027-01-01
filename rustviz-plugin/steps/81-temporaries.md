# The String lasts to the end of this side

In `let ok = c && make().len() > 2;` suppose make returns a
String. On the first way make produces a new value, len borrows
it, the borrow ends, the comparison supplies its answer, and
the temporary String is dropped. On the second way none of
these events happens. There is one receipt of ok on either way.

## Which place is borrowed?

Use the straight-line rule for borrowing a fresh result from
steps/20-lists (20-receivers, a6a1ead88). Start with the
ordinary ground producers and immediate shared calls in this
branch. A direct receiver requires the compiler's exact shared
adjustment. An address written as a call argument requires
the written shared borrow. Both require the unadjusted complete
production of the owned value. In particular an ordinary local
used as a receiver still lends the actual local. The temporary
has no binding and is never an available name for an edit.
Passing its address to a function returning a ground result
cannot communicate that loan to another name in this fragment.
Storing the address in a variable would need another rule.
Rust can extend the lifetime of the temporary past the
semicolon in that case.

Keep the producer, the loan of the temporary and the end of
the temporary as distinct events. As in the straight-line
rule, the address identifies its unique preceding producer.
The call consumes the address. Destruction consumes the
original temporary once. Dropping is distinct from a loss
of the address. For example, in

    let ok = c && make().len() == make().len();

both loans end in written order. Both Strings then drop in the
opposite order.

## A · Where must each end occur?

Use Rust 2024 on the pin. The cases here are consequences of
rustc_hir_analysis/src/check/region.rs, in particular resolve_cond,
resolve_expr and the 2024 tail expression rule. For a fresh
ordinary call operand there is no extending binding. Follow the
enclosing nodes up to the first destruction scope as in
rustc_middle/src/middle/region.rs.

* At entry to a terminating evaluation remember the height of
  the outstanding list. Each new destructor goes on the list
  on production. A storage end without a destructor is scheduled
  on entry to the producer. On completion consume this suffix in
  reverse. An argument of an outer call survives evaluation and
  completion of such a nested evaluation.
* Statements end after delivery, including a discarded result.
  A block tail ends before destruction of the block's locals.
  A match arm has its own scope. An ordinary condition ends
  before entry to the selected block. A pattern subject is
  different, as in [32](32-tested.md).
* Each child of a logical operation has its **own** terminating
  evaluation. A logical left child which is itself a logical
  operation can omit the redundant scope. Its own children
  account for all new entries by induction. The same applies
  at a logical condition. Only a selected right child starts
  the evaluation. These facts apply equally to the two
  consumers of [80](80-short.md). A let condition is not an
  ordinary operand.

On the instruction side read the actual uses of the private
local on **each ordinary walk**. In order require storage,
production, a direct reference, a drop when required, and the
end of storage. This differs from counting occurrences in
topological order. In a test a single production and loan can
be followed by a drop and a storage end on **each of two edges**.
Conversely two copies on one edge do not pay for one missing on
the other. Check the pointer chain and the call input. Require
a reserve in the borrow set at that reference, the actual loan
facts, the ordinary lifetime and the formal input constraint as
for a named loan. Include this issue in the full comparison with
the compiler's loan sets, including the union at joins. Only
then project to effects on named owners. Neither a pointer to
another place nor another instance of the same type can pay.
Check ordinary drops against the elaborated graph of [21](21-if.md).
Account for cleanup mentions separately.

## B and C · A switch just before the drops

The physical boundary for an ordinary conditional test is a
switch. A terminating evaluation can place exactly the same
destructions on both exits of that switch. Before starting the
next public choice, finish those ends on the actual chosen edge.
Keep the original switch for the lifetime and initialization
analyses. Only these ends and private storage operations can
intervene. In particular no user code, other choice, write to
a name or insertion point moves past them. The ground results
hold no lifetimes. Dropping them in the caller cannot give
another name access to them. A named loan used in preparing
one can still have its own end. The same incoming histories
reach the first editable cut, with precisely the measured
states and loans there. This projection makes no claim that
the machine first dropped the value and then read the Boolean.

With the stored consumer the output place can be filled before
destruction. Apply the dormant-write rule of 80. The physical
write still contributes to the initialization analysis. The
answer in a slot already in use changes only at the real
common assignment. Named earlier arguments of an enclosing call
keep their own constraints and stay in force through the right
side and its destruction. No named access answer can come
from the line of the anonymous temporary.

## D to F · Give each temporary one column

Use the straight-line column “the temporary String”, its pale
line, the ordinary call borrow and the triangle at the last
character of the scope. An immutable loan for len uses the
sentence “len borrows the temporary String immutably until it
returns.” Number occurrences for the whole function, including
those skipped on a visit. Neither a local event number, nor
the line, nor the name of a called function suffices to identify
the occurrence. Use the order of completed written producers,
distinguishing the two calls on one line above. The two
borrow arrows go out in order. The two triangles are on
different tracks in reverse order.

An end due on one side only is certain **there**. A skip
creates no debt and gets no such mark. The ordinary fork rule
of 80 places the marks on just the entered leg. No hollow
triangle on the common continuation can pay for an earlier
destruction. Check the scopes on selected written operands
against the independently positioned events. Derive the
owner, type, access, consumer, words, times and sets of visits
again before reading the marks. Retain the ordinary inventory,
identity, track and source link comparisons. In particular an
otherwise silent Boolean expression containing a temporary
cannot lose its fork.

The premises about the compiler concern its translation of
these source forms on the pin. For an observed path the
ordered uses, facts and ordinary drops are checks, not guesses
from the receiver's type.
