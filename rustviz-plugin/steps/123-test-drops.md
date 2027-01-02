# Which evaluation supplied the temporary?

In a while body try `if let None = find() {} else {}`.
The call returns an Option of String. No branch moves out of the
option. On every evaluation the test inspects its discriminant,
and the temporary still needs a drop.

The input is an event in a whole history. Its event number includes
the witness prefix. It must keep that number because a reference or
an obligation can span the header. The choice dispensing the drop
has a different domain. It is a turn **in one visit**. Only the
turns of this visit are drawn and only these turns are present
when the page reader relates the operations to their scopes.

Number each test starting at zero on entry and again after each
crossing of the header. Apply this when creating the operation,
including on visits that will later be used as witnesses. Trimming
only the most recent witness would give two different identities
to the same destruction. The compiler machine already starts
an empty list of turns when it follows an edge to another visit.
Each drop must still carry the receipt of the actual input of
that turn. Changing just the ordinal or just the receipt must fail.

For ordinary completion in Rust 2024 expect a drop at the end of
the success block of an if let, and before entering the other arm
on failure. Expect a match to hold its input to the completion
of the statement. A jump can leave the same storage sooner.
Check such a path separately against the order of the compiler
drops before deciding where the earlier end belongs.

## False at a while let

The dispatch can go straight to a Drop instruction. In
[at_the_test](123/test_results.rs) the failed test enters the
block dropping the anonymous input. The instruction *after*
that drop leads out. Closing the test on arrival at the Drop
instruction left it without a test.

Follow the selected compiler edge. Keep a drop of the actual
tested local inside the arm even on this immediate failure.
A drop of an unrelated local is not evidence that a temporary
belongs to the decision. Relate its use and destruction as on
an ordinary if let. In the heading and at the call, identify
the keyword of the condition separately from the pattern that
inspects the result. The drawing can identify a loop from its
function. The reader has the source tokens before the test.

## The two ends at a header

The loop arrows are for places already present on arrival. An input
produced by evaluating the test has no such arrival. Split its own
column at the decision. Follow one stroke to destruction in the body,
the other to destruction at failure. Neither has a lower ring. What
comes out of the body can go back to the header, while what comes
out of failure reaches the continuation. The ordinary loop arrows
still account for named places and control.

The comparison gets the input from the contract of the test, and
requires both legs and one destruction per visit. It recovers the
visits of each leg from the selected compiler arm. A join on this
private column, or a stroke continuing to the next evaluation, would
leave an unmatched line. An entrance releasing a loan on a named
place is still owed at resumption, with the same support as before.

In the first otherwise accepted drawing, the successful leg read
"The if block." Rustc's selected edge enters the loop body. Test
the two labels separately, including the wrong label the previous
reader would also have accepted. The failure triangle links the
keyword as well as the call and closing brace. Both triangles
are on the last row of the test scope. The separate legs are what
distinguish destruction before taking the exit from destruction
after the body. Nothing from this scope reaches another test.

The drawing and reader continue to share the representation of a
variant input, the type vocabulary, and the admitted source
range of each operation. For an anonymous result that needs destruction,
replay requires a compiler Drop of its local. The
reader reconstructs this relationship and the ordered legs.
We test the choice of words and the hover targets on examples.
