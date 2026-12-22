struct Node {
    val: i32,
    next: Option<Box<Node>>,
}
fn main() {
    let mut list = Node { val: 1, next: Some(Box::new(Node { val: 2, next: None })) };
    let mut cur = &mut list;
    while cur.next.is_some() {
        cur = cur.next.as_mut().unwrap();
    }
    cur.val = 5;
    println!("{}", list.val);
}
