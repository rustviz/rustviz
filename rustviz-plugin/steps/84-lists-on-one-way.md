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

## Examples

* [Three earlier examples](20/a_choice_of_titles.rs) check both
  tips and dots. On line 5 red and blue are alternatives. On
  lines 14 and 24 red is owed twice and blue once. Even with
  two agreeing marks the wrong support must be refused.
* [Lists in the arms](84/choosing_lists.rs) include two different
  counts of elements and a pop as a value.
* [Shelving books](84/shelving_books.rs) includes a push or a
  clear in a logical expression, and a title taken out before
  and after a choice.
* [Inspecting lists](84/inspect_lists.rs) distinguishes replacing
  the whole list from changing a list through a mutable borrow.
  In after_a_sale, rustc accepts the change to red after replacing
  the whole list on that way. Before the common print the same
  change is refused. The other arrival needs the old definition.

## Before the lender is born

The wider comparison lost two pages. In
[let_in_if_arm](../tests/arm_local_lender_outer_holder_1498.rs)
a list of slices exists before the choice. A local String in
one arm lends it another slice. The page check rejected the
permission to read the list before line 42. Rustc permits the
read before the choice, including before this String even
exists. It refuses a read after the choice because the String
is then gone on the way that borrowed from it.

The false premise was that an inactive lender has already
expired. The active set is an interval. There are **two**
ways to be outside it. Check an end against the ordered
scope exits of the visit. Expiry by a close can affect a
break only if that exit is earlier than the break, even when
the list that acquired the reference is already present.
That also works for an owner still active but hidden by
another binding. A mutation or a move still has the cut
given by its own instruction.

## The private place of a selected value

In [storing a list](84/storing_lists.rs) a choice can supply
an assignment or a whole argument. Rustc accepts the examples.
The trial page said it could not check the functions. The
consumer reads a private result in both shapes. The carrier
map omitted the inner positions of that result. For a call
such as `print_titles(if ready { vec![&red] } else { vec![&blue] })`
rustc needs the loan through the call. The incomplete map
only reached the end of the construction.

Save records a delivery into the same compiler destination
as the selected operation. It consumes no extra instruction.
Thus it passes all the typed positions of its selected input,
with exactly the variance of the result. The operand begins
when the supplier produces it. The end of the preceding demand
can touch that beginning, for example at construction. Counting
a new beginning at the later Save record could leave a spurious
gap. Use the same start to find both a connected demand and
any obligation bridging a conflict. As before, take the end
from the actual consumption of this private place.

For an assignment this interval joins the demand made by the
new installation. It is private. No statement can be inserted
after delivery to this temporary and before that store, even
when an arm still owes scope exits. For a call a later argument
can contain a real break. There the private input itself must
answer for the debt, including the links to the supplier.
The independent check starts from the typed positions required
at the consumer and traces them back through Save. Verify the
actual private place, the selected leaf and its use on the
compiler walk as for other private deliveries. A saved product
never licenses a use of a direct address argument.

Two further checks matter at this private delivery. The pin
renumbers the lifetimes in the destination of the final
move. Testing equality including those numbers incorrectly
rejects that move. Compare type structure by the existing
predicate for a lowered operand. Keep the separate proof of
positions, issue sets and periods against the compiler. For
a link to this argument, follow the Save to its real supplier.
The private local never has an independent name or a token.

### The private destination also has one type

[one_choice](84/setting_the_table.rs) makes two lists *before*
choosing one of them. The first trial with Save could draw a
list built separately in each arm. It still could not check
this one. On the first walk our written account required only
red at the saved input. Rustc gives the private place for the
selected result both lifetime predecessors. It still releases
blue at the entrance to the first arm, as the use of second
is missed and the demand is disconnected on that walk.

Index these positions by the choice supplying the private
result, the same way that a declared slot indexes its own
positions. In the forward account every visit to that choice
has the very same result cells. In the inverse account let
prerequisites meet also at these private result positions.
No event number is shared. Stop at the next such position or
named position when forming the relations common to the body.
This is the same proof as for the two shelves. None of this
permits following the *issues* of one visit on a different one.

## The public reading of a passed result

In [for_one_visitor](84/a_temporary_shelf.rs), the finished page
says that using books after the choice can fail because title
has gone out of scope. Rustc rejects that added use. The
reader of the installed page nevertheless said the issue and
the list were unrelated. It followed the arrow into as_str
and looked for another arrow between as_str and push. The
existing sentence on the first arrow already identifies both
calls and carries links to both.

Read that delivery on the visit of the mark. A link to the
head of the receiving call and the words about passing a
result connect the inner operation to that input. Recover
the receiving call independently from the linked arrow
for its mutable receiver. Preserve the date of the input.
This contributes to the possible paths back from that place.
It gives no right to invent an issue or extend one past
an expiry. Rustc checks the consequences of a proposed edit
including its owner and sites.

A second independent check failed in change_the_list. After
line 45 the page says the change to red on line 44 prevents
reading books. Rustc gives E0502 there and another E0502 at
the change to blue. The latter is owed only on the way which
used shelf. Both are true. A single earlier unconditional
conflict suffices to explain the refusal. The other diagnostic
must still belong to a possible supplier.

The reader was stopping at `let shelf = &mut books`. A mutable
address of a value containing references gives access to the
same inner positions. Follow that access in both directions
on its own visit. The mutable loan of the whole is separate
evidence of the address and does not become a possible supplier
of its own elements. The same distinction applies when this
address is the receiver of the call.
