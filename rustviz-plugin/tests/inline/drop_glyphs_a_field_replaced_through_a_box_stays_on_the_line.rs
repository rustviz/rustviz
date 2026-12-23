struct Node {
    next: Option<Box<Node>>,
}
fn main() {
    let mut list = Some(Box::new(Node { next: None }));
    let mut done = None;
    while let Some(mut node) = list {
        list = node.next.take();
        node.next = done;
        done = Some(node);
    }
    println!("{}", done.is_some());
}
