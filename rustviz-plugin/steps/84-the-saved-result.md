# The lifetime of a saved result

    fn select<'a>(long: bool, p: &'a mut String,
                  q: &'a mut String) -> &'a str {
        let red = first(p);
        let blue = first(q);
        if long {
            red
        } else {
            blue
        }
    }

Here first takes a mutable reference to a String and returns
a string slice. Try a read through q just before red in the
first arm. Rustc gives E0502. Try replacing the entire if with
red and inserting the same read before that red. Rustc accepts
it. In both cases the address returned here comes from p.
The difference is the assignment of blue to the return place
on another visit.

## Two questions

1. What is the value returned here? Start at the selected
   return and trace producers back in time. A copy reads the
   receipt in force there. A reborrow also reads a particular
   receipt. A call requires each selected input at this call.
   This is the same question as at a delivery to a variable.
   Check the real return operand, each adjustment and the
   transfers back to the parameter lifetimes on this visit.

2. What must stay borrowed? Take the return place as a
   destination in the [existing lifetime graph](67-carriers.md).
   Add an edge from each named source, including the relevant
   sources of a call result. Accumulate the edges on all visits.
   Seed this graph only with loans issued on the current visit.
   At the return place include the loans of its direct producer
   here too. In particular a loan through a mutable parameter
   on a different visit has no seed on this one. A loan made
   before the split can reach the return place by an edge
   from another visit. It can do so even if the actual value
   in the source variable has changed. Last use of a particular
   receipt cannot discharge this obligation.

Neither the lifetime graph nor the selected value suffices
for the other answer. Require all the loans of the selected
address to be in the set owed to the return lifetime. For
unrelated input loans do not infer any additional edge merely
from the appearance of two names in the same declaration.

## Checks

The compiler has one return local. Its reaching definitions,
the issued loans, and the graph of regions are different
evidence. Check the origin against the selected definition.
Check all required loans against transfers from the other
locals into the return local and against the lifetime promised
to the caller. Include only loans actually issued by this
point. A prior future demand does not forbid reading a name
before the loan starts.

Read the age of an outstanding loan from the compiler at each
break. A lifetime demand can outlast the particular name and
even the address that first caused it. As with another local
reborrow, a restriction on the old contents of a pointer ends
when that pointer is replaced or goes out of scope. The loan
of the place it came from can still reach the caller.

The publication check must also find these obligations without
the drawing. Follow the definitions of the compiler's pointer
locals, with zero for the return place. Compare with all
the paths between named receipts in the written bodies. Check
the selected operand and check each reason for keeping a loan.
This includes a reason with no current name. Removing the
reason on just one arm, attaching it to an older loan or
showing a local release must be detectable.

## The final adjustment

For a body with a mutable adjustment, the private destination
of the body is filled by its last expression. The locals of
the body die in reverse order. Only then is the private
address reborrowed into the return place. The parameters
outlive that instruction. An explicit return has no such
outer adjustment. In the two cases the source occurrence,
hence the row, can be identical. Using that row to order
the last reborrow before every local death would reject
the compiler's evidence even for an unmodified saved name.
Check the boundary between locals and parameters inside
the ordinary closing sequence.

## Replacing an input

    fn first_and_next<'a>(mut p: &'a mut String,
                          q: &'a mut String) -> &'a str {
        let title = first(p);
        p = q;
        p.clear();
        title
    }

Rustc accepts the write through p. Writing through q
instead gives E0499. The end at the assignment concerns
access through the **old** p. The lifetime of the
reference installed there requires an exclusive borrow
through q. The chosen value for the caller still comes from
the first call.

An incoming parameter and the result are independent sinks
for transfers. A given issue can reach both, several
parameters, or one position alone. Keep the name of every
sink reached by a transfer. Check the terminal event of each
mutable parameter with exactly the same rule whether or not
the result is a reference. That event is not an early
storage death. In case of several demands, the last one
accounts for the final boundary. The return lifetime has no
local end. A replacement or local storage death still cuts
the restriction on the base first.

At the compiler level the regions of these sinks can
coincide. For example a parameter and the output can both
name 'a. Assignments into either can reach the other in
the region graph even where no value was transferred
between them. Sum the obligations of all sinks at each
declared lifetime, then follow the outlives constraints.
Only those obligations can explain extra edges at the
declared lifetimes and in regions they outlive. Preserve
the independent reachability checks of the selected
addresses. Neither equality of lifetimes nor equality of
current pointees suffices to say that a particular operand
supplied the result.

## Reading the checks

In [keeping_the_title](84/keeping_the_title.rs), compare
`two_names`, `each_name` and `another_name`. In
[finishing_a_borrow](84/finishing_a_borrow.rs), compare
`reading` with `explicit`. Try a later edit using
[the replacement](84/changing_a_saved_pointer.rs) in
`new_input`. In [two_ends](84/two_ends.rs), `independent`
gives a control with three equal declared lifetimes and two
distinct obligations. Check the two
endpoints of each arrow and then its date.

The [internal changes](../src/steps/audit/tests/answers/saved_result.rs)
remove just one of two loans on one arm, a payment at a break,
a reason at storage death or the cut at an overwrite. Others
insert a spurious obligation on a name with the same lifetime
or assert an early release. The [installed
check](../../rustviz-lib/tests/delivery/short_circuit.rs)
removes only the link to the result type in a copy of the
public page. It must be possible to recover that range from
the source alone, including when the function is nested.

## A borrow can be the only sign with a date

    fn one_line(p: &mut String) -> &mut String { let name = &mut *p; name }

The key promises an explanation at the loan when there
is no release arrow. No gap need have a row of its own.
Use the same terminal obligation at the source of a named
borrow as for the sender of a call argument. This includes
a delivery whose two ends are separated by the closing
brace. Check the sentence against the required lifetime of
that issue, including when the same function holds a
second name whose last use is local.
