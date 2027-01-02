# After a check

    let stamp;
    assert!(open && { stamp = ticket; true });
    println!("{stamp}");

On this compiler in edition 2024 the program type checks.
Replace && by || and rustc reports E0381 on the last line.
A drawing that counts both legs of the && as ways to the
next line would say that stamp may still be empty. Giving
the || only the right leg would lose precisely that case.

Use A in the sketches in after-an-assertion.html. The key
needs to say that we follow ordinary completion. The
drawing leaves out what happens when a check panics. That
already applies to a checked addition, a subscript and an
ordinary call that can panic. As before the drawing predicts
neither which way executes nor whether a test will pass.

## A · Project the old test onto one continuation

Give [the ordinary test](80-short.md) only its successful
continuation. At the root require true. A built-in Boolean
negation reverses the requirement. At a logical operation
there are just two possibilities.

* The bypass would fail the requirement. Then both operands
  must be checked in sequence, each with the original
  requirement. Keep the complete occurrence and both inputs
  in order. A skip at this operator would be a false claim.
* The bypass would meet the requirement. Then the left
  operand is a normal test with two continuations, and
  the right operand, when entered, has the original
  requirement. This is exactly the ordinary fork with its
  ordinary alternative without a body.

Stop at any other expression. It is evaluated in full and
tested. A block returning a Boolean has a value. Short
circuits *inside* the block can make their own choices
before that test. Do not propagate the requirement through
a block, a comparison or a call. A literal is still tested
by a switch on this compiler, even in assert!(false).

The counts follow by giving the unused continuation zero
ways in the induction of 80. Take T for success. A required
conjunction costs T(left) times T(right), with the larger
width of the two. A required disjunction costs T(left)
plus F(left) times T(right). Give the right operand a
sibling. Exchange the answers when requiring false.
This is also the count obtained by giving a leaf the
number of its normal evaluations, multiplying successive
checks and retaining only forks with two continuations.
For (a || b) && (c || d) there are four ordinary walks.
For (a && b) || (c && d) there are three. In the second
example the left conjunction is an ordinary test. Both
outcomes of the left group can finish the assertion.

## B and C · A successful edge still reads its input

Require a direct invocation of the standard assert macro.
Look for the generated negation and a single private
diverging call on failure. Require a compiler-supplied
constant message without a written message argument.
A message can itself contain a borrow, a move or even
another assertion. It is evaluated only on failure. A
claim about its inputs and the preceding loans would need
a way to show those evaluations on a path with no ordinary
successor. A macro name by itself is insufficient evidence.

Check the typed switch and both edges for every demanded
leaf. One route can pass through a private destruction and
storage changes before arriving at the failure call.
Account for that route, including the identity of its
failure invocation. For normal continuation check any
destruction in its own order against the retained-drop
graph. Match the successful unit supplied by rustc to the
whole macro. A choice whose bypass already answered a
later test can also complete a required check. In that
case its recorded input must be the Boolean just computed
by that actual bypass. No extra switch was taken.

The value consumed by the first successful check must
survive as evidence for the whole operation, even if
intervening code changes the name or moves the owner of
a borrow used to obtain it. It is a Boolean. The record
requires no loan on behalf of the value itself. Ending a
temporary or a loan still needs its own compiler evidence.
In particular, a test of make().is_empty() can drop its
String before the next operand, with a separate drop on
the path to the panic.

## D through F · What can the page promise?

Projecting away a failed assertion cannot grant a new
edit before the assertion. For every entered prefix in
the written condition at least one ordinary suffix exists.
That follows by induction from the leaf rule, even for a
literal. The only code that disappears entirely is the
private suffix with no user expressions or gaps. Use
the original borrow and move data for each editable point.
Only after a check can an edit rely on having passed it.
A use in a conditional right operand still has to be
accounted for at a preceding gap.

Check from typed syntax which logical dispatches have two
continuations and which must have both inputs. Read their
suppliers and complete occurrences, and the unit result.
Count from the original graph up to normal returns. Require
the same ordered alternatives, including a determined turn
after a bypass, and the same kinds, positions and releases
as in an ordinary test. The public page uses the existing
signs. Test the edits recovered from it with rustc. In
particular try to move a ticket twice, change an owner
before the checked use of its reference, and read a stamp
whose installation can be skipped.


### An edit on the containing row

In `open && { assert!(ok); true }` the interval after
the semicolon is an actual opportunity for a statement.
An edit is owed there even with no changes in any column.
Its byte belongs inside this block, although its line
need not follow the line of the opening brace. Test
membership by the insertion position. For an edit at a
line start use the line-start rule as before. The check
applies even to a block containing only calculations.

When a whole assertion occurs inside an arm, the compiler
supplies its unit with a zero-width generated span. Use
the checked invocation of the macro as the occurrence of
that instruction, just as for a format operation.

A single checked expression without a logical connective
has the scope of the generated test. For example the drop in

    assert!(
        answer().is_err()
    );

belongs at the closing parenthesis of the invocation.
An initial trial used the end of the written input for
every check. It missed this case because the examples
with temporaries had logical operators. With a logical
operator each operand has its own temporary scope. Use
the input's own end for such an operand and the check's
end for anything still due after evaluating its input.
Let the temporary reader account for destruction on
success, even at a generated position. It must identify
the actual owner and the context of the already checked
invocation. The reader of the result uses rustc's
temporary scope tree independently.

### Evidence and limits

In [testing the condition](84/testing_the_condition.rs),
`checked_today` is the assignment control. The last two gaps
of `a_second_ticket` have a required move on just one visit.
In `after_a_borrow` the borrow ends at the call's return or
at the bypass. The [installed checks](../../rustviz-lib/tests/delivery/short_circuit.rs)
recover these permissions and the inline edit in `in_a_test`.
The [negative controls](../src/steps/audit/tests/assertions.rs)
reverse the tested outcome, transpose or omit a leaf, swap
the delivered Booleans or offer the ticket again after the
assertion.

As an additional experiment, replace each leaf by a function
taking a different String and returning a Boolean. Enumerate
every parenthesization and every choice of logical operators
through four leaves. Include the negation of each test and
two mixed placements of negation. For each of these 204
programs, evaluate every assignment of truth values and
record the ordered leaves visited on success. The remaining
parameters drop in reverse order. Compare the set of pairs
of lists with the moves and drops of the compiler visits.
All 204 matched and drew. This checks finite instances,
including joins which look alike at the end. The continuation
argument above covers nesting beyond those instances within
the existing limits.
