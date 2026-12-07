// #2023 sibling: `as_deref_mut()` (rendered before the fix too).
struct Node { val: i32, next: Option<Box<Node>> }
fn bump_all(head: &mut Option<Box<Node>>) {
    let mut cur = head;
    while let Some(n) = cur.as_deref_mut() {
        n.val += 1;
        cur = &mut n.next;
    }
}
