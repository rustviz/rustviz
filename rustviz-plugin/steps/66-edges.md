# One address and all its constraints

This is a change to the account of suppliers. Keep exactly the functions,
compiler, breaks and drawings of [70](70-pointers.md). In particular
keep [28](28-fresh.md) as the only rule for alternative installations
in this step. Write `i` for the occurrence of an issue **on a visit**.
Write `s` for a slot, the same slot on every visit to the declaration.

## A and C · Two questions at a transfer

* Which loans does a particular receipt require? Follow the delivery to
  its contributing operands, taking the union of their immediate issues
  and all the ancestors of those issues. A literal and an incoming
  parameter contribute no local issue. A transfer through an unnamed
  pointer retains all the previous ancestors. These are the obligations
  of this value on this visit.
* Which other names can transmit a lifetime requirement? For a delivery
  to `s`, include an edge `r → s` for every contributing read of `r` or
  reborrow through `r`. Include the edge even for an empty set of local
  obligations. Collect the edges over the **whole function**.

For each visit, seed each slot with the obligations of its receipts.
Close under the second relation, in the direction of transfer.
[The source account](../src/steps/values/choices.rs) visits each pair
of slot and issue at most once after discovering it. A pair is in the
result precisely when it is a seed followed by a finite path of these
edges. One direction follows by appending an edge to the witness path
and the other by induction on the length of a shortest such path.
This argument allows cycles. No event index is ever carried from one
visit into another.

**Lemma for this domain.** At an installed slot on a visit, closure
adds nothing to the first answer. In 70 apart from 28 the one written
installation supplies a fixed set of operands. Any contributing read
must first have its own installation. Induct on the order of these
installations on the visit. Every edge into an installed name has its
particular predecessor on this visit, already accounted for. By the
proviso in 70 a mentioned reference still has a receipt even if the
value has moved. On the separate rule 28, the
only incoming issues are fresh direct borrows. There is no incoming
edge from a named pointer at all. In particular this lemma concerns
issues generated on the visit. It would be wrong to deduce from it
that a shared instruction after the join sees just one loan.

Thus the requirements at a dispatch and at each editable break computed
with these sets agree with 70. A straight visit's own obligations are
still counted through installation, inspection, use, and the end of
a saved operand. The same first conflicts give B.

## D1 · An equality of reachability relations

On the instruction side use three separate accounts.

1. Walk the actual transfers. Record the path to the operand and
   the public and private issues in order. Require the positive
   evidence of 19 at each step, including the constraint at a
   reborrow and the precise point of each installation.
2. In [the body graph](../src/steps/replay/loans/relations.rs),
   use compiler locals as vertices. Seed the assigned place of each
   loan with its index in `BorrowSet`. A reference move or copy gives
   an edge. A reborrow gives an edge **in addition** to its own loan
   if it has one. Include the actual temporaries and every arm. The
   private records of a formatting operation have their separate
   package proof. They never supply a named result.
3. In the outlives graph use the compiler's strongly connected
   components as vertices. Start from every issuing region in the
   input relations and propagate the indices in topological order.
   Check the positive edges of the input against the compiler graph
   and require no local issue at a universal region.

For every carrier require the second and third sets equal and the
first path contained in that set, without repetition. The second
calculation starts with places. The third starts with regions. A
spurious path in only one graph therefore fails even when all
the present uses happen to give equal live intervals. Membership
of the first path alone would miss that case. In 28 still reconcile
the full list of common locals, the two indices and the selected
one at every step of the chain. The join, transition and gap checks
of 70 apply without change.

## D2, E and F

The [page check](../src/steps/audit/contract/basis/chains.rs)
takes the obligations from its independently recovered paths. It
continues to charge the entrance to every departing keeper, with
the written uses that have become unreachable. By the lemma it
can still take these paths alone on this domain. No information
has been removed from the checked history or the page. Hence
the correspondence of marks, truth of the claims and recovery
of the answers follow by substitution in 70.

For two installations in general the lemma fails. In particular
a lifetime requirement can arrive by an edge written on the other
arm, even when the actual receipt on this arm is an unrelated
address. Nor is reachability in the second or third graph a
sufficient condition for an active restriction. The loan must
first have been generated and must have survived every intervening
point. Those are the next questions.
