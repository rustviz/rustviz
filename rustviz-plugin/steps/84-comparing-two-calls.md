# Comparing two results

    let same = hold(&a, &b) == hold(&b, &a);

Each hold has two inputs with the same lifetime and returns
a shared reference. At the comparison both sets of loans
are still required. See
[the examples](84/comparing_book_titles.rs).
The two input lists use the same names in different orders.
Each result arrow links to its own two inputs.

Use the rule for [a saved pointer](20-comparing-references.md).
The temporary pointer can be supplied by a call. Read that
call before taking the shared address required by the operator.
The place that receives the result must coincide with the one
whose address is taken, with no other user or write. There
can also be a reborrow between delivery and taking this last
address. For example the right argument in at_the_end includes
a mutable reborrow. Keep the date and issue of the reborrow.
A correctly typed outer shared address is insufficient to
establish the inner loan. Check each edge of the inner region
separately, both into and out of the saved pointer.

The reader uses the compiler's adjustment list and the raw
type at the corresponding occurrence. It requires an action
for a reference result with the callee inside that operand.
As elsewhere, each submitted call is matched with the resolved
item at that position. The rule is the same in a short-circuit
operand, a list and a print. Key the argument by the position
of the written comparison. Neither the spelling of the method
nor the final type of the boolean identifies the operand.

In 324 combinations, the 72 notices for comparisons are
gone. 323 draw. One line has a score of 17 in the original
per-line check with limit 16. It passes that check if the
body goes on the next line. All 18 functions of the lesson
draw. The installed reader checked 865 hovers and 299 edits.
In five additional functions remove each inner edge in turn,
leaving the outer loans in place. Each change must be refused.
