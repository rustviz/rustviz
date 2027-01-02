# What did the test read?

In [flag](117/before_the_split.rs) the last demand for the loan of
`a` is at the declaration of `p`. Rust can read `a` in the condition.
That read prevents a later use of the old `p` on **both** paths.
Only the first path installs a new address in `p`.

The test is an ordinary evaluation before the split. **Charge each
access at the instruction that touches its place. Follow the result
of the evaluation to the switch.** The two can have different dates.
The switch selects a successor. The chosen arm starts with all the
effects of computing the test.

## Which access?

| Written subject | Access to the name | What selects the arm |
| --- | --- | --- |
| `if a` | Copy of a boolean into a temporary | The temporary |
| `if a > 2` | Copy of the operand before the comparison | The comparison result |
| Scalar `match a` or `if let 1 = a` | Copy in the switch itself | The scalar |
| Variant test of `a` | Read the discriminant of the current value | A private integer |
| Scalar `*x` | Load through the current receipt of `x` | The scalar or a use of it |
| `yes(n)`, `ask(&a)` | Copy of `n`, shared borrow of `a` respectively | The return value |
| `if let None = tag(word)` | Move of `word` into the call | The tag of its anonymous result |
| Lone `match a { _ => … }` | Place mention, which can require a reference lifetime | No switch |

These cases are exercised in [test_inputs](117/test_inputs.rs),
[reading_twice](117/reading_twice.rs) and [which_variant](117/which_variant.rs).
The [source walk](../src/steps/values.rs) evaluates the input, then
opens the turn. Reading a named tag leaves the whole enum in place,
even for a non-Copy enum. The [compiler walk](../src/steps/replay/control.rs)
consumes the operand of every switch in one place. It can directly
read a named place, load through a pointer or take a value from
private storage. For a tag assignment, replay now reads the enum
at that statement and stores its supplier in the integer temporary.
A tested call result stays in its original place for [its own
destruction](32-tested.md).

[The switch table](../src/steps/lowered/flow/cases.rs) checks the
place mention, tag producer when present, exact operand, keys,
candidates and real and imaginary successors. On this compiler a
discriminant access is a shallow read. A plain variant test requires
no new loan. The mention supplies the place and span. An exhaustive
set of explicit variants has a checked `FakeRead(ForMatchedPlace)`
on its impossible exit. No selected path takes it. The declaration
check of `p` uses a different fake read, `ForLet`. It can be the
last demand for an otherwise unused reference.

## What was there before?

Separate the initialization of a name, the current contents of the
place, the actual extent of a borrow, and the possibility of asking
for it again. Apply the same access rules to each input above.

* A shared loan can continue across a read. A named exclusive loan
  can already have ended at its initializer, a store through it or
  the completion of an argument. A later read can be the first
  obstacle to extending it. An unnamed argument can end there too,
  with no surviving name to question.
* A write through a pointer or a call taking mutable access changes
  the reaching contents. A direct replacement installs a new
  receipt. Check the replacing drop when owed. A value arriving
  back after a move has its own installation.
* Follow the actual address held on this visit, including a returned
  address and a choice of two inputs. Test every required issue.
  An earlier incompatible access wins even when a later test is
  also incompatible. Reassigning a reference ends the old receipt's
  eligibility for a later loss. Leaving its scope does too.
* In `selected`, reading `a` obstructs only the visits on which
  `p` borrowed `a`. In `first_read`, the second test supplies the
  reason only on the visits that bypassed the first.

[Replay](../src/steps/replay/loans/invalidations.rs) starts with
rustc's invalidations, including those of ended loans. It requires
an explanation for each access at the first applicable instruction,
including when the old name is gone. The [page check](../src/steps/audit/contract/basis/conflicts.rs)
works backwards over operations. For every claimed read conflict it
also [looks up the reserve](../src/steps/audit/witnesses/dates.rs)
and checks the interval against rustc. No earlier instruction after
that reserve on this visit may conflict with that exclusive loan.
The cited instruction must conflict. The reason and its support
use the [same operand](../src/steps/audit/occurrences.rs).

## Where is the change drawn?

A [point](../src/steps/page/branch/table/paint.rs) can put a dot on
one column and stop several other strokes, including a stroke whose
access changes on only some visits. The [layout](../src/steps/page/layout/flow.rs)
can put an upper ring beside a plain test dot only if the test left
room on **every incoming column that divides**. Check the last
position of each stroke. A loss on `p` needs a visible stretch of
unavailable line before its ring. In `together` the test changes
neither dividing column, so they can share the height of the dot.

The [independent check](../src/steps/audit/marks/branch/lane.rs)
still reconstructs both stops and requires a positive length and
the right access between them. [Tests](../src/steps/audit/tests/paths.rs)
change the date, substitute another genuine read, give both histories
the same wrong reason and shorten the intervening line by one pixel.

## How can an edit point at the pattern?

For a direct scalar `if let`, rustc can put E0503 on the literal
pattern, even on a different line from the operand. The
[installed check](../../rustviz-lib/tests/common/page/loans/edits.rs)
accepts this location only for that code and the exact pattern
range paired with the exact named operand in the edited syntax.
A name inside a call or calculation does not qualify. Keep the
checks of the original issue, later demand, kind and date. The
student's link and read date still belong to the tested name.

The admitted syntax is unchanged. Matching a reference to an enum,
field patterns such as `Some(_)` and the library method
`Option::is_none` remain outside this step. Partial moves are separate.
