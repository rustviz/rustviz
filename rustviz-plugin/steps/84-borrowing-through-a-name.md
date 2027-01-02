# A borrow through a name

The page at 83f59d131 says it could not check four bodies.
Rustc accepts all four. In [which_number](84/who_lends_a_number.rs)
we choose between a pair containing a reborrow of number
and None. Before None, rustc allows a write to second. At
the common line before printing bag it rejects writes to
second and through number. Both are possible again after
the print.

There are two independent questions.

1. Does using this position require that lifetime? A reborrow
   through a name has a prerequisite at the **outer** position
   of the name. In the pinned MIR the region of number must
   outlive the region of the reborrow, which must outlive the
   second region of bag. All assignments to bag use that same
   position. On the path through None it can therefore still
   require the original loan of second. If we borrow the
   pointer itself, place that prerequisite one level further
   in. Reading through a reference cannot change the outer
   lifetime of the pointer. This edge goes one way even for
   an exclusive reborrow.
2. Which loans occurred and are still connected to the use?
   Take the issues and periods of the visit as before. There
   is no reborrow on the None path. The demand for the loan
   of second at the definition of bag there can be separated
   from the issue by a gap. In use_after there is no such
   gap because the later assignment through number needs it.

The previous construction seeded each reborrow with the issues
of its ancestors. That tells us about the current visit only.
It loses the prerequisite on a visit skipping the reborrow.
Give the typed positions this edge wherever the address of a
name is used. Forward propagation then uses the existing body
graph. In the page check trace a request for the copied or
reborrowed lifetime back to the binding, crossing visits at
bindings and selected private destinations only. Keep issue
numbers private to each visit. The agreement check still uses
the compiler's own outlives edges and liveness.

In two_books the single borrow through title precedes both
assignments. Both red and blue have that prerequisite even
before the test. We can observe it by demanding their incoming
values. Only the assignment on the selected path borrows
through book. No new statement position or new kind of fork
is needed.
