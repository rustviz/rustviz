# What leaves the Box

Moving `*b` takes its value out of the Box. The allocator still has work to do. A call on the empty Box in rustc's elaborated MIR proves that the allocation will be freed. It cannot by itself show that a value is still inside.

## Before

The [main census](before/main/box-summary.json) on `03256c4a3` finds 235 explicit calls to the Box destructor on normal paths on 119 programs. It includes calls to the outer and inner Box separately. Other intact Boxes can be dropped with a single ordinary Drop. There is [one additional explicit call](before/extra/box-summary.json), with a field move. [The focused set](before/focus/box-summary.json) combines the 120 pages with these calls and two controls with a whole Box. [The two new pages](before/examples/box-summary.json) add 16 functions exercising intact, empty and refilled Boxes, patterns, separate exits, two layers of Box, a Box in a field and a field inside a Box.

| Main compiler evidence at the original drop site | Scope | Replacement | Of these, with a separate drop of contents |
| --- | ---: | ---: | ---: |
| Dereference missing on all inputs | 70 | 19 | 0 |
| Dereference present on some inputs | 30 | 9 | 39 |
| Field changed | 90 | 3 | 54 |
| Missing whole contents and fields | 7 | 0 | 3 |
| Box itself missing on some inputs | 5 | 0 | 2 |
| No missing move path | 2 | 0 | 1 |

These are counts of blocks. Rustc can send several exits through one block. A value present on only some inputs at that block can still be certainly present on one return and certainly absent on another. A move inside a nested Box is also a change below the outer Box.

[The census](../../tools/box_payloads.py) uses the reverse drop check as its index. It independently matches the receiver of each deallocation in the compiler dump, records initialization of its move paths and collects the separate drops under it. [The main records](before/main/box-calls.json.gz) include both the source moves and the old captions.

[The compiler probes](../../tools/box_probes.py) make one insertion at a time, compiling only to metadata. [Of 67 insertions](before/examples/box-probes.json), rustc accepted 21 and refused 46 with E0382, each with a primary span inside the insertion and a prior move span. In `refilled`, moving `b` before the store also prevents the later store. The first check expected a single diagnostic. The revised check requires a second error to point both at its own later use and back to the inserted move. Two extra reference probes confirm the state just before that store.
