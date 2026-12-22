struct Node {
    next: Option<String>,
}
fn main() {
    let mut node = Box::new(Node { next: Some(String::from("a")) });
    node.next = None;
    println!("{:?}", node.next);
}
