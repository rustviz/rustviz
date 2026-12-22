struct Node {
    value: char,
    next: Option<Box<Node>>,
}
fn reverse(mut list: Option<Box<Node>>) -> Option<Box<Node>> {
    let mut done = None;
    while let Some(mut node) = list {
        list = node.next.take();
        node.next = done;
        done = Some(node);
    }
    done
}
fn main() {
    let b = Node { value: 'b', next: None };
    let a = Node { value: 'a', next: Some(Box::new(b)) };
    let flipped = reverse(Some(Box::new(a)));
    if let Some(first) = &flipped {
        println!("starts with {}", first.value);
    }
}
