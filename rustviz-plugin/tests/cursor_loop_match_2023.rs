// #2023 sibling: a `loop` + `match` cursor through as_mut. Stack overflow
// before the fix.
struct Node { val: i32, next: Option<Box<Node>> }
fn last_val(head: &mut Option<Box<Node>>) -> i32 {
    let mut cur = head;
    let mut last = 0;
    loop {
        match cur.as_mut() {
            Some(n) => {
                last = n.val;
                cur = &mut n.next;
            }
            None => break,
        }
    }
    last
}
