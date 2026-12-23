#[derive(Debug)]
struct Node {
    value: u32,
    next: Option<Box<Node>>,
}

fn append(head: &mut Node, value: u32) {
    let mut current = head;
    while current.next.is_some() {
        current = current.next.as_mut().unwrap();
    }
    current.next = Some(Box::new(Node { value, next: None }));
}

fn main() {
    let mut head = Node { value: 1, next: None };
    append(&mut head, 2);
    append(&mut head, 3);
    println!("{:?}", head);

    if let Some(second) = &head.next {
        println!("Second value: {}", second.value);
    }
}
