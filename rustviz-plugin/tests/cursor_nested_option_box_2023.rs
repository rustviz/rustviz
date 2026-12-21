// #2023 sibling: a doubly nested Option<Box<..>> (a node's leaf, inside the
// list), each reached through as_mut. Stack overflow before the fix.
struct Leaf { val: i32 }
struct Node { leaf: Option<Box<Leaf>>, next: Option<Box<Node>> }
fn bump_leaves(head: &mut Option<Box<Node>>) {
    let mut cur = head;
    while let Some(n) = cur.as_mut() {
        if let Some(l) = n.leaf.as_mut() {
            l.val += 1;
        }
        cur = &mut n.next;
    }
}
