# The second round missed by 1,020

24 December, 03:40 UTC. I stopped product repairs on the measured tree. I am replaying the five intervening commits from source, to assign the increases. No expanded exceptions.

| 4,706 pages, 4,705 judged | Starting | Round one | Round two |
|---|---:|---:|---:|
| Raw contradictions |12,861|10,398|9,157|
| First match |10,690|8,257|6,993|
| Frozen ten proofs |8,319|5,910|5,180|
| Goal |||4,160|

All 9,157 raw verdicts were reproduced exactly. Review now covers 1,468 programs. `type_names_itself` still could not be judged. The sixteen decisions with cases and programs are in PROGRESS at 03:39:38. Fewer holder questions (748 to 351), destruction (676 to 285), misplaced exits (366 to 103). More releases (994 to 1,178), more operand destinations (664 to 1,001).

## What I got wrong

I assumed that if a mark identifies a real instruction and its source span, I can first decide what happened in MIR, then move or merge its mark for the drawing and still say it happened here. That fails as soon as a reader's place in the program spans several different compiler points. The strict checker has the opposite problem when it tries to recover an instruction from the row. The two need the same unit to talk about.

* **An exit can have no visible branch.** `alias_d_other` L15, `second`. The end is real on the failing edge inside the assertion. The success edge reaches the use of `second` on L16. Round one said "When assert!(...) is false". That is no condition written in the program. The judge said undecided. Round two took the generated condition away. The page still says "second isn't used on this branch" on a row on which the reader cannot see a branch. The judge now sees the later use and contradicts it. Both states of the page are bad. The `Option<Case>` used when placing the mark represents both an unconditional event and an event whose condition cannot be shown. 503 of the 1,178 release questions are about a later use, up from 323.
* **A sequence within one operation looks like a statement boundary.** `borrow_end_nll` L70, `(m1,m2) = (m2,m1)`. The page proves that the tuple and two separate temporary reference locals are sole keepers, at points 22 and 27 in `swapped`. It gives them three columns. There is no written statement between the right and left sides. A span inside the lowered operation got into `BodySource.boundaries`. The lifetime proof establishes a real keeper at that point, without proving that the point is between two written statements. 618 of 639 destination complaints mention a temporary in the mark or reason. I do not assume that these are all bad lifetimes. The judge can also follow a real, necessary temporary too far.
* **The side of a junction matters.** 570 questions. `Plan::junction` takes a state from a neighbouring piece, relabels it as a junction and sets the row to the dot's row. At an end this can say the field still owns the value its owner just dropped. At a fork it can describe the state before the test as the state after it. An edge witness proves the neighbouring state and says nothing about a state at the dot.

## A different decision

Make a table of places in **written source** first, as carefully as the table of MIR locations. Give a written operation its entry, its distinct exits and its enclosing arm by identity. Register gaps by the adjacent written statements, including same-line boundaries by byte position. Do not count a boundary internal to one lowering. Associate each operation with the complete set of compiler points and cuts it covers. This must be checked independently by putting an actual marker before or after the operation and locating the marker in the corresponding body.

Compute what crossed each cut, not an event for each compiler step followed by an attempt to choose a visible recipient for it. Follow a value through unnamed locals internal to one operation up to a written sink, a real drop, or a verified keeper across a written gap. Give a release the cut and arm on which it is visible. Require a proof that all continuations in that visible arm support its reason. A failure path internal to an expansion needs a decision about hiding it in the approved hide list, with a count. It cannot be printed as if the visible continuation had lost the loan. A fork or end has its own event. It cannot carry a state unless it has a gap of its own.

The test should go both ways. Every displayed fact must be true at the written site it names, and every effect crossing that site's boundary must be shown or accounted for by the hide list. Plant a use on a sibling exit, make an inside boundary count as a written one, substitute the incoming for the outgoing state. Keep both the old and new counts. Changing the row matcher until the contradictions go away would not test this.

I would keep the compiler tables and the words crate. The design change belongs between them, replacing independent guesses about a source position in `source`, `limits`, `routes` and the drawing. I am holding off product changes pending discussion. Meanwhile I can measure which existing proofs compare different sites, replay the commits, finish test ports and check the release corpus.
