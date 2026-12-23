struct Node {
    next: Option<String>,
}
fn main() {
    let mut node = Node { next: Some(String::from("a")) };
    node.next = None;
    println!("{:?}", node.next);
}
