// #2023: the repro. A cursor walk over a linked list through `cur.as_mut()`
// made Flow::call_targets and Flow::target_address recurse without end
// (stack overflow): as_mut's result from the previous pass feeds its own
// receiver. The fixture renders without panicking.
// (NC3: "cur's mutable borrow ends" at the end of the pass was false;
// vfix2's base_dies_holder_keeps removes it, pinned in corpus.rs.)
struct List { next: Option<Box<List>> }
fn walk(head: &mut Option<Box<List>>) {
    let mut cur = head;
    while let Some(n) = cur.as_mut() { cur = &mut n.next; }
}
