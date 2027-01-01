# Where the Book uses list expressions

The [fixtures](../tests/book) contain 127 files with 169
function bodies. Compile each file as its own crate with the
pinned compiler and edition 2024. Count a body only if the
proof and both panels succeed. A notice for an omitted helper
does not hide a drawing of its caller.

In the join with 65-brackets, **39 whole files and 65 bodies**
draw. Among the 19 files with `vec!`, **3 whole files** draw
and **2 more have a drawing of main**. That is 6 of the 23
bodies. The other 17 stop at a source boundary. None of these
17 fail the agreement check. The table gives the first
boundary in the typed source, including more detail than a
general notice on the page. Later constructs in the same
example may need work too.

| File under tests/book | Drawn | What the reader encounters |
|---|---|---|
| [c8_02_vec_index_ref](../tests/book/c8_02_vec_index_ref.rs) | All | On L3 third borrows an element. The use on L4 still needs v. |
| [c8_03_vec_get_match](../tests/book/c8_03_vec_get_match.rs) | — | L3 `v.get(2)` returns an Option containing a borrowed element. L5 also binds third in a match pattern, which the notice identifies. |
| [c8_04_vec_for_ref](../tests/book/c8_04_vec_for_ref.rs) | — | L3 iterates by shared reference with `for`. |
| [c8_05_vec_for_mut](../tests/book/c8_05_vec_for_mut.rs) | — | L3 iterates by mutable reference with `for`. |
| [c8_07_vec_index_copy](../tests/book/c8_07_vec_index_copy.rs) | All | The copy into first on L3 ends the borrow before the push on L4. |
| [c8_15_vec_for_by_value](../tests/book/c8_15_vec_for_by_value.rs) | — | L3 consumes the list in a `for` loop. |
| [c9_04_question_option](../tests/book/c9_04_question_option.rs) | main | In first_plus_one the `?` on L2 can return from the function early. |
| [c9_06_panic_branch](../tests/book/c9_06_panic_branch.rs) | — | The arm starting on L3 calls `panic!` and has no ordinary continuation. |
| [c10_01_largest_generic](../tests/book/c10_01_largest_generic.rs) | — | L1 declares a type parameter. The caller on L13 needs that generic signature and a slice conversion. |
| [c13_04_thread_spawn_move](../tests/book/c13_04_thread_spawn_move.rs) | — | L5 spawns a thread with a moving closure and joins the handle. The result type of join is outside the lesson. |
| [c13_06_iter_map_collect](../tests/book/c13_06_iter_map_collect.rs) | — | L3 uses an iterator, a mapping closure and collect. |
| [c13_07_into_iter_filter](../tests/book/c13_07_into_iter_filter.rs) | main | L6 of shoes_in_size filters a consuming iterator with a closure and collects it. The list of two Shoe values and its move into the call draw. |
| [c13_08_iter_mut](../tests/book/c13_08_iter_mut.rs) | — | L3 uses `for` over a mutable iterator. |
| [c13_09_iter_sum](../tests/book/c13_09_iter_sum.rs) | — | L3 calls sum on the iterator made by iter. |
| [c13_10_iter_next](../tests/book/c13_10_iter_next.rs) | — | On L3 v1_iter has a slice iterator type. |
| [c13_12_closure_borrow_then_use](../tests/book/c13_12_closure_borrow_then_use.rs) | — | On L3 only_borrows has the type of a closure capturing list. |
| [c15_07_refcell_borrow_mut](../tests/book/c15_07_refcell_borrow_mut.rs) | — | On L4 c is a RefCell. Its borrow guards have run-time rules. |
| [m_05_while_let_pop](../tests/book/m_05_while_let_pop.rs) | — | L3 repeats a `while let` and binds top on each successful pop. |
| [m_13_return_ref_from_vec](../tests/book/m_13_return_ref_from_vec.rs) | All | The result of first refers to a String in v. The call in main keeps v borrowed through the print. |

Repeated traversal is the largest group. Five examples use
loops directly and another four need iterators outside a loop
in the source. A truthful picture would have to say which
values the iterator keeps borrowed or owns between successive
calls and when its final use or its destruction releases them.
