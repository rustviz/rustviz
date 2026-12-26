# A transfer that begins and ends at one dot

In [the reader's example](checked-0.png), `y = if c { y } else { m }`,
the dot used to say both that `y` moves into itself and that it may do
so. There is one such move. It takes place on one arm. The store after
the join happens on both arms. The drop on replacement also depends on
the arm. All three sentences now have the corresponding pieces.

The producer asked whether the operand ran on the way to its own dot
and, separately, which operands could fill the store. It needed to ask
which of those operands reached *this* dot. A loan or move can reach a
dot from a different line. Even an unnamed alternative such as a literal
or a whole structure can fill the intermediate place. The checker uses
its existing reachability question on the contributing stores. The
drawing carries the resulting choice to both witnesses of the same
transfer at the dot. It also takes the compiler's operand span for both
witnesses. See [the implicit field of `..p`](checked-1.png) and
[the split version](checked-2.png).

Two successive actions on the same dot still need two explanations.
The order of incoming stores now includes the point that supplied the
value, so that two arms of the same store can have different positions
relative to an earlier move. Compare [two possible](seen-0.png) with
[two certain moves](seen-1.png), and [a copy](seen-2.png) with
[two field alternatives](seen-3.png) and [a whole alternative](seen-4.png).

## Scope of the comparison

On the parent, 133 of 20,761 writes on 72 main pages had multiple
suppliers, 277 inputs in all. Five shared a dot with another write.
The extra pages had three such writes out of 311. See
[the order check](../../tools/supplier_order.py).
There were 2,973 move and 1,211 copy sources, with 2,453 named move
receipts and 30 named copy receipts. Two self copies had generic
assignments. There were also 520 move and, including those two,
1,181 copy sources with no named receipt. The named-pair test cannot
judge those. The control programs cover both forms.

Checking each choice separately allowed both answers through. The
[new test](../../tools/transfer_pairs.py) pairs the compiler points,
slots and method, then requires a common claim, piece, choice, degree
of certainty and printed answer when the endpoints share a dot. It
rejects six separate planted changes per good pair. On the parent
16 of 20 such transfers agreed, with one difference in certainty and
three in pieces. Now all 20 agree, with 120 changes rejected. The
three controls went from 9 of 23 to 23 of 23, with 138 changes rejected.
The 2,483 arrow pairs and 2,463 pairs on separate dots are recorded
separately. Their certainty differed in 457 and 456 cases respectively,
unchanged. An action in an arm and a receipt after the join need not
have the same certainty. Those differences have no blanket verdict.

[200 compiler checks](delivery-probes.json) gave 140 acceptances
and 60 E0382 diagnostics at the inserted use. They include taking a
field from `..p`, then using the moved or retained field before or
after writing the new structure back. [Source](../../tools/delivery_probes.py).

Across 4,705 main drawings and the same size notice, all 582,340 marks
paired. Only 17 dots on 11 pages changed. Seven had changed reasons,
one removing the contradictory sentence and six focusing the piece
(five moves and a copied field). Ten others changed order. Two dots
on one of the 74 extra pages also changed order. All 398 active tests
passed, with three ignored. The nested subprocess is counted once.
The compressed pairs keep the old and new claims. The other files
record counts, hover links, compiler checks and browser hits.
