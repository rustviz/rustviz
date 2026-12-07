// NC3 sibling: a linked-list append with a `while let` cursor (cur keeps the
// reference into node.next when node goes out of scope, and writes through it at L13).
struct List {
    val: i32,
    next: Option<Box<List>>,
}

fn append(head: &mut Option<Box<List>>, val: i32) {
    let mut cur = head;
    while let Some(node) = cur {
        cur = &mut node.next;
    }
    *cur = Some(Box::new(List { val, next: None }));
}

fn main() {
    let mut head = None;
    append(&mut head, 1);
    append(&mut head, 2);
    println!("{}", head.unwrap().val);
}
