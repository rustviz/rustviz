struct Node {
    value: u32,
    next: Option<Box<Node>>,
}
fn append(head: &mut Option<Box<Node>>, value: u32) {
    let mut cursor = head;
    while let Some(node) = cursor {
        cursor = &mut node.next;
    }
    *cursor = Some(Box::new(Node { value, next: None }));
}
fn main() {
    let mut list = None;
    append(&mut list, 1);
    append(&mut list, 2);
    let mut sum = 0;
    let mut at = &list;
    while let Some(node) = at {
        sum += node.value;
        at = &node.next;
    }
    println!("{sum}");
}
