# One entry for the existing histories

A path in [68](68-receipts.md) is a word of choices in evaluation
order. Its events, operands, receipts, gaps and witnesses have local
numbers. A complete family has a leaf for each word. Every leaf
returns. Here is the first change to that representation.

## A · What is complete

Keep one complete choice tree per entry. Each leaf goes either to
Return or to a nonzero entry. Entry zero is the function entry and
cannot be a destination. Number entries in order of discovery,
scanning complete trees in order,
leaves from left to right. Discover a new number only when it is
the next unused one. Every tree must have been discovered by the
time we start checking it. At the end every discovered number must
have a tree and every word must belong to exactly one tree.

This gives every entry a finite prefix. A self-loop cannot authorize
its own presence. Conversely every finite walk can be read to its
last leaf by induction. There is a unique next tree or a real return.
Matching all keys and destinations compares the same walks, including
every finite prefix of an infinite walk. Mapping a value cannot change
an edge. Equal leaf contents cannot excuse a missing arm. Expansion
and a test for equivalent arrival records are separate obligations.
A graph alone does not prove that a transfer was the right one.

Embed the old family by giving it a single entry with a return on
every leaf. Removing this constant information inverts the embedding.
The enumeration, pairing, path indices, local numbers, singleton
test, choice masks and serialization are unchanged. Thus each use by
`values`, `replay`, `Plan` and `Member` receives the same sequence,
including the order of simultaneous releases. There is no change to
the pages in this commit. The separate 69 examples still use their
existing route until they can make the same journey through 68.

## C · Why the old end survives

Fix a generation on an ordinary prefix. On each continuation follow
its restriction until its **first** removal. Count an early removal
before the instruction, a primary kill at its own phase and an end at
an entrance on that entrance. If the base is replaced or its storage
ends, keep the possible later need of the object separately. If an
issue is generated again, the new generation starts its own question.
A continuous bit need not have been generated just once.

Now take a function in 68. There is no way back. Every prefix extends
to a complete word. On that word the issuing instruction occurs at
most once. Backwards demand from uses and the requirements of lifetimes
stops at definitions, with union over alternative continuations.
Thus the portion connected to generation on this word has exactly the
right endpoint of the interval construction in 67 and 68. A later
disconnected interval cannot restart the bit. A primary kill can
truncate the restriction sooner, just as in 68. Its first removal
is therefore the old end, with the same witness and phase. A requirement
through return keeps the existing outward convention. Two different
continuations can already have different ends. The uniqueness used
by the old check is **per word**, with the same grouping at equal
dates. This argument does not require changing the old transfer.

## Predictions before the first run

Compare the page bytes of every standalone step fixture on the
parent and this commit. Expect the same compilation outcomes, notices,
inventory and both panels down to the last byte. Existing tests should
remain green. Reject a lost leaf, an invented disconnected cycle or
a reference to a tree that has no definition. Accept a reachable
cycle with no return, without treating it as a straight lesson.

A small program can require exponentially many arrivals. Begin seven
shared references at `&x`. Shift them right in reverse order in the
body of `while c`. Give the first one `if b { &x } else { &y }`.
Read all seven after the loop. Both x and y are i32 parameters.
I expect rustc to accept it. After seven iterations there should be
128 distinct ordered lists of incoming addresses. Each outcome of
each decision counts in the borrow check, even with unchanged b.
Reading the seven references on the way out distinguishes these
lists. With n references the same argument gives 2ⁿ.

```rust
fn read_seven(a: &i32, b: &i32, c: &i32, d: &i32, e: &i32, f: &i32, g: &i32) {}

fn remember_addresses(c: bool, b: bool, x: i32, y: i32) {
    let mut first = &x;
    let mut second = &x;
    let mut third = &x;
    let mut fourth = &x;
    let mut fifth = &x;
    let mut sixth = &x;
    let mut seventh = &x;
    while c {
        seventh = sixth;
        sixth = fifth;
        fifth = fourth;
        fourth = third;
        third = second;
        second = first;
        first = if b { &x } else { &y };
    }
    read_seven(first, second, third, fourth, fifth, sixth, seventh);
}
```

For the wider step, charge reached records and their finite choice
trees against the existing function limits before allocating the
next expansion. In particular 128 distinct arrivals exceed 64 ways
if represented separately under that limit. Predict an omission for
this function on that accounting. Keep its source and the drawings
of smaller neighbours. Give the measured dimension and limit in the
inventory. This is a forecast for the wider step. The present commit
adds no new member, limit or wording.

## After the prediction

The shift program compiled on nightly-2026-05-01 in edition 2024.
Starting at the single initial list, prepending either target and
removing the last entry gave 2, 4, 8, 16, 32, 64 and 128 lists.
This enumerates the transfers. It makes no claim about how often
the body runs. The agreed notice for exceeding the cases limit is
“Not drawn, because its loop has too many different cases: `f`.”
