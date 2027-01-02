# A list can get a reference on just one way

In the earlier [list join](20-joined.md) an incoming list could
not get a new supplier on a single arm. This also excluded a
read followed by pop on the right side of `&&`. Consider

```rust
let mut books = vec![&red];
let changed = ready && {
    books.push(&blue);
    true
};
println!("{books:?}");
```

The last operation needs red on both visits. It needs blue only
on the first. One unconditional pair of arrows would overstate
the debt. Two tips meaning one or the other would miss a return.
The very same problem arises after a choice of two shared
references when one requires both books and the other only one.

## What changed since 65

The ordinary [end rule](67-carriers.md) already takes the union
of the ordered **individual** ends. Every end has its own source
loan, occurrence of the last demand, words and exact set of
visits. The authority to draw one end implies nothing about the
authority to draw another. Combine two ends on different visits
only if all these particulars other than the visit agree.
Recompute access on *all* visits through that height, including
visits without the mark. Following the skip must leave the end
for red visible and remove the end for blue from that selection.
This is the existing rule of the key for following a fork.

The [two shelves](84-reference-elements.md) require a second
change. Combine the lifetime variables of a name across all the
visits, including interior positions. Keep the sources and dates
of actual issues separate. A loan issued only on one leg cannot
enter any period on the other leg. A loan already made can be
required by a position even on a visit skipping the transfer.
This is why it is insufficient to union the current contents
of a list at the end of the choice. The earlier pop in
[earlier_book](20/a_choice_of_titles.rs) can transmit an obligation
which only begins during a later push.

## What the existing page can promise

At a break keep every contributing holder and its own last use.
Use the ordinary joined restriction when a holder occurs on
only some arrivals. In a line for a variable with several
loans, test each restriction separately for its support. If
two holders give the same restriction on different visits, their
union can be certain. A shared end still needs the ordinary
survivor test after all the releases at that operation.

Check the release support independently by starting with the
ordered payments of each owner at its last demand. Check the
permissions as the conjunction of the edits at the actual
arrivals. Neither calculation depends on the number of arrows
in the proposed picture. The locations, arguments, adjustments,
lifetimes of elements and deaths of any private temporaries
still have to be proved on each walk. Before admitting a
larger domain, verify the matching of private deliveries in
an arm and the cases where a holder changes the answer to
an earlier insertion.

## Two assumptions that used to hold by exclusion

In `shelves` the page in the trial copy said the function could
not be checked. Our reading of the compiler put the implicit
inspection of the new binding on the construction on line 5
or 7. Rustc has one inspection of books on the common continuation
of the two arms. As for a reference, date that inspection at the
closing brace on line 8. The construction and the write still
belong to the chosen arm. The proof needs a lifetime position
in the binding to owe the inspection, whether outer or inner.

In `add_either` the page again said the function could not be
checked. Rustc still needs the *incoming definition* of the
empty vector across the switch. That definition is used by a
later push whichever way control goes. Before the push a change
to either book is legal. After the choice each book is needed
on one arrival. We had asked for an issue already made when
looking for the last switch with a possible later use of the
definition. That extra test had no effect when every held loan
was issued before the switch.

Keep the two dates separate. For a receipt with a local loan
on this walk, take the last dispatch with a possible later use
of the receipt. From rustc this is liveness across the test
for the same installed definition. From the source it is an
occurrence requiring that receipt on a continuation of the
prefix. This information belongs to the definition. For the
loan itself intersect the resulting demand with the interval
**from the actual issue onwards**. This is already required for
assignments in straight code as well. In particular the
inspection of an empty list before the choice cannot put
either book under a restriction.
