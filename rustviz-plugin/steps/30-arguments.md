# Choosing an argument

In [refill](30/refill_argument.rs), at the start of the second
argument, does `s` own a String? On one visit it has supplied
the first argument. On the other visit `t` has supplied it.
Now `s = u;` can have a drop. On both visits the second argument
will get the String that came from `u`. The first argument still
gets its own original String. Nothing about a shared destination
licenses using the same receipt twice.

[83](83-arguments.md) extends the rule to reference inputs and
[84](84-waiting.md) lets an earlier address wait through a later choice.

## The rule

Keep [assignments](29-stored.md), [the check of first
conflicts](29-conflicts.md) and [reading suppliers](29-reading.md).
In the ordinary class of functions with choices, add this rule.

* Take a direct call in statement or result position, including
  the tails and arms inheriting those positions, or immediately
  on the right of a simple assignment statement to a non-unit
  ground place. Use the direct calls of the earlier language.
  Require **all** actual operands of this call to have ground
  types. The call can have several arguments.
* A **whole argument** can be a non-unit choice of ground type.
  Give that choice result position, with the new rule recursively.
  Thus the terminal call in an arm can itself be given chosen
  arguments. An arm can contain a borrow, including a call with
  borrowed inputs under the old rules. A chosen argument does
  not hold a reference over the next choice.
* Keep the other arguments straight throughout. A choice buried
  in a calculation, in the block of an ordinary argument, in a
  test or in an operand of another such call stays outside.
  The special class of [28](28-fresh.md) is unchanged.
  Apply the earlier spelling, scope and silent read rules. In
  particular a calculation in an ordinary earlier argument can
  rule out a later write even when the compiler accepts the program.

The difference matters for the notice. In
[which calls](30/which_calls.rs) the `if` in `direct` is a whole
argument to a call with two numbers. In `waiting` the receiving
call takes a reference. The same is true of `receiver` even though
the borrow of the vector is implicit. The notice for these cases
names the call's reference argument. The choice in `sum` is only
part of an argument. It retains the earlier notice. For the new
reason the [reader](../src/steps/audit/choices.rs) requires an
immediate argument of the claimed form on a call with a reference
among its **adjusted** actual types, including a method receiver.
A descendant choice cannot serve as that witness.

For the [cost](../src/steps/written/branches.rs) compose operands
in sequence. Calls contribute neither a new choice nor repeated
visits to an argument. Use the limits of [21](21-if.md), including
64 complete words and 8 simultaneous lanes. The two forks in
[two_arguments](30/two_arguments.rs) have cost (4,2).

## A · From supply to consumption

Work in Rust 2024 on the same pin with the convention of
ordinary completion. In particular we do not specialize the
ways according to the values of the arguments or test.
Distinguish **supplying one argument** from **entering the call**.
The former transfers the value out of its producer, just as in
[2](2-values.md). The latter consumes all the arguments, then
supplies any return value on the normal edge.

**Prefix lemma.** Just before evaluating argument `i`, the
evaluated prefix of this call has exactly one operand per
position. Each operand denotes the value obtained on this visit
at its own supply. All moves out of named places needed to
prepare the prefix have happened. Evaluating argument `i`
cannot consume, overwrite or change any preceding operand.
After the last argument exactly this list is consumed by this
call. Outer waiting lists are unchanged.

In the [source semantics](../src/steps/values.rs), index the
induction by the stack of waiting calls and the destination of
the expression. The prefix is initially empty since the direct
function name executes nothing. An old argument inherits the
straight rule. In particular an operand of a read records the
event of the read, which in turn records its incoming receipt.
A new argument gets a fresh temporary destination. Use the
delivery lemma of [23](23-results.md) with `Save` in place of
writing to a new name. It follows the arm tails through blocks
and further choices. It occurs once per visit to the argument,
at the chosen terminal, before the closes of the blocks whose
tails passed that destination down. Use structural induction
at a call in such a terminal, finishing the inner list first.
The temporary has no source name. Append the saved index to
the prefix after these closes. No later operand can write to
an earlier event. This gives the induction step and the final
list. For [the nested call](30/nested_choice_arguments.rs),
the result of `keep` can thus supply the argument of `take`
only after `keep` has consumed its own argument.

For the converse inspect `rustc_mir_build/src/builder/expr`.
In `into.rs` the ordinary call case evaluates the function and
builds a spanned operand per argument in order, threading the
current block, then records the moved operands and terminates
with `Call`. In `as_operand.rs`, `as_local_call_operand` and
`as_call_operand` pass the call's temporary scope through the
expression scopes. The unsized parameter exception cannot apply.
An `if` or `match` is an rvalue even with two equal literal
arms. `as_operand` therefore returns `Move` of a temporary,
including for a scalar. In `as_temp.rs` the builder allocates a
fresh local, evaluates the expression **into that place**, and
schedules the value drop for the enclosing lifetime. In
particular the destination outlives the selected arm. The scope
of a different temporary at a block tail can end earlier in
2024. The destination-passing induction of 23 applies within
the argument. An arm local can therefore drop **after** the
supply and **before** the call. See [send](30/argument_then_drop.rs).

The fresh local is distinct from named places and from every
other such local. The transfers into it on different arms are
alternative definitions. On each ordinary visit there is one
definition and one consuming move. No reference to that place
is introduced. By the prefix lemma its value cannot be dropped
as well as passed. This agrees with the retained drops on the
actual ordinary route. For a copy, distinguish a `Copy` of
the source from the `Move` of the operand temporary. Only the
former answers what happened to the source. A local in a later
argument can even use the same named column again, with a new
receipt. The conclusion about the prefix is unaffected.

**Instruction reader.** The [outline](../src/steps/replay/outline.rs)
finds the selected HIR occurrences from the compiler route.
For each immediate chosen argument, index the call path and
argument ordinal, retaining the whole expression span and
the selected terminal extent. Seek that operand on the actual
ordinary `Call`. Check both spans. Require `Move` of a whole
unnamed local distinct from the return place. Two destinations
cannot get the same temporary. This search is per visiting route
and reads no proposed operand list. The
[walk](../src/steps/replay/mod.rs) must find a supply into that
very local while the corresponding choice is open. The actual
read, call, calculation or constant must belong to the terminal
extent. Recover the type from the local declaration. Keep the
event, turn, consuming location, call and ordinal until the
operand is taken. The turn must have closed by then. Require
an empty table at return. This also distinguishes two supplies
of the [same literal on one row](30/one_row_arguments.rs).
Compare the complete instructions, histories, orders, closes,
drops and answers with the source account as in 21 through 29.

## B and C · Inserting a statement in a later argument

One can edit the block of the second argument in `refill`
while the first argument waits. At such a cut project away
the anonymous operands. Keep every actual read, move, write
and drop and its position. This projection commutes with
the initialization and demand transfers on named slots.
Indeed, a saved place is disjoint from every place named
by a proposed edit. Its consumption makes no demand on the
old name. All effects used to prepare it are on the earlier
side of the cut. A direct argument of an ordinary call keeps
the earlier accounting, including any uses in its own block.
A future named use, even in another argument of this same
call, still contributes to demand. It cannot be discharged
by the existence of a saved value with the same origin.

For a precise cut, between a completed non-unit argument
and the next there is no insertion just at the comma. A
break in a later block is after entry to that block. Use
the ordinary bracket and the [instruction frontier](24-reading.md)
there. Its named state is exactly the one just described.
An inserted statement cannot redirect the enclosing non-unit
destination. For a call in unit tail position keep the
semicolon rule of 21. Meet the verdicts over all visits to
the physical break, including ways differing only in earlier
operands. In the [second example](30/earlier_input.rs) the
first argument has taken the original `s` on every such visit.

For the loan projection, no earlier operand still being
prepared for this receiving call can carry a borrowed address
across the fork. A direct shared or exclusive argument to
an inner call obeys [25](25-calls.md) and is finished at
that call. A named reference can still be needed in a later
arm. The proof of [27](27-suppliers.md) uses its actual
demand, which remains in the named projection, and the first
conflict test includes the earlier moves. An owner moved to
an argument is lost to a new use through the old reference
even if the argument waits. See [last](30/borrow_in_input.rs).
There is no new source of demand on a ground temporary.

For a silent arithmetic read the deadline is inherited from
the consuming expression. A chosen argument has its own
visible supply. The calculation it terminates has to reach
that supply with its inputs unchanged. A write in a later
argument may then follow. Conversely, an earlier ordinary
argument with no intervening visible result cannot cross a
change to one of its silent inputs. The writer closes the
reads within each terminal but retains the pending outer
reads. The [reverse instruction check](../src/steps/replay/questions.rs)
stops at `Save` in the first case, follows the enclosing
consumer in the second, and checks the actual receipts
and intervening exclusive calls.

## D1 and E · Owed transfers

The questions are which value each arm supplies, at what point
it leaves its producer, which argument receives it and what
intervenes before the call. Keep the original convention for
an argument arrow. It dates the transfer **out of** its source
and names the eventual receiver on ordinary completion.
Any callee result keeps its own date. A call still has no
independent claim of entry merely for having an argument. A
student can therefore find the intervening drop of `b` in
`send` below the transfer from `y`.

Follow `Call.args` through `Save` to the supplier on this visit.

1. At a name, produce the ordinary transfer arrow to the
   call, the change on the source and the function sign.
   On that sign repeat the transfer with its own evidence.
   All three link the use and the actual callee. In
   [always](30/take_a_choice.rs), two arrows from one name
   have different use tokens and different support.
2. At a forwarded whole result, including a whole copy,
   keep the earlier result sign at the supplying call. It
   names and links the receiving call too. The usual
   consecutive-event rule can pair this with the supplying
   call's last argument arrow. There is a `Save` between
   this result and its consumer, so this result cannot be
   grouped with the latter across a join.
3. At a literal, computation or scalar call, give the
   selected supplier its own function sign for the recipient.
   It links the terminal expression and the call and states
   the type. With this sign the assignment deadline used for
   a calculation in 29 is visible here too. At [L8](30/literal_input.rs)
   this rule deals with the sum, whose two individual reads
   are silent. The `x` on L7 has a separate copy arrow.

By the delivery and prefix lemmas the classification is
exhaustive and exclusive. Each supplying occurrence belongs
to one immediate chosen argument. Its use or terminal site
and the receiving path determine the ordinal in the written
call. Even equal values on the same source row have distinct
written spans. All visits reaching the same occurrence agree
on both ends, the type and the mode. The construction can
therefore unite their support as in 21. Multiple signs can
identify the same call. The identity of the supply comes from
the incoming occurrence. There is no new public column or
claim about access to the temporary itself. The real names,
closes, drops and breaks still have their full obligations.
In particular a transfer in the prefix can vacate a column
for an [assignment inside a later arm](30/earlier_input.rs).

## D2 and F · Recover the argument

In the instruction history, recover each waiting value from
its **consumer**. For a write use the result-place proof of
29. For a call require a turn for that choice with the supply
inside it and its end no later than the call. Check the leaf
against the selected body and the producer against the leaf.
For a calculation check its tree and result type. Charge the
save and the supplying operand once. The
[contract](../src/steps/audit/contract/results.rs) requires
every save to be used. A read in the prefix can acquire its
transfer obligation only on visiting the consumer. Check
emptiness for any sharing of a grey stroke in event order,
after collecting all these obligations.

For an attached sign there must be a transfer endpoint at
its actual coordinates. Require the whole ordered caption.
For a free sign recover both the **event**, from the first
item, and the **call**, from the subject. Use the printed
index for this particular visit. Require an obligation at
that event with the same call. Check all the words, visible
ranges and support, require its row and date and consume it
once. This separates a scalar supply from a result of the
same call. In [equal](30/one_row_arguments.rs) a visit sees
two free signs for one function token on one row. Taking
either obligation twice cannot account for both. The
[sign reader](../src/steps/audit/marks.rs) checks exact
coverage. The geometric check requires separate ink at their
positions, also for signs on disjoint alternatives.

For uniqueness start from the caption and the two underlines.
A supplying use lies in one terminal and one argument of that
particular receiving call. A forwarded result identifies the
supplying path and the receiving path. A scalar sign gives
the whole terminal as well as the callee. So one recovers the
role and position of every chosen operand using the page and
the source, independently of the colour. Follow the printed
arm order and use the earlier order of tracks within a row.
The signs for the final result, if any, are governed by the
old destination rules. There is no inference about actual
control flow, concrete argument values, unwind drops or
execution of the called function from this reading.

See [histories](arguments.rs), [page checks](page.rs),
[changed operands](../src/steps/replay/tests.rs) and
[altered pages](../src/steps/audit/tests.rs).
