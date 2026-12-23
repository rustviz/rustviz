struct Node {
    val: i32,
    next: Option<Box<Node>>,
}

fn bump(head: &mut Option<Box<Node>>) {
    let mut cur = head;
    while let Some(node) = cur {
        node.val += 1;
        cur = &mut node.next;
    }
}

fn main() {
    let mut list = Some(Box::new(Node { val: 1, next: None }));
    bump(&mut list);
}
