struct Node {
    value: i32,
    next: Option<Box<Node>>,
}

fn remove_second(head: &mut Node) -> Option<i32> {
    match head.next.take() {
        Some(second) => {
            head.next = second.next;
            Some(second.value)
        }
        None => None,
    }
}

fn main() {
    let tail = Box::new(Node { value: 3, next: None });
    let middle = Box::new(Node { value: 2, next: Some(tail) });
    let mut head = Node { value: 1, next: Some(middle) };
    let gone = remove_second(&mut head);
    println!("{gone:?} {}", head.value);
    println!("{}", head.next.is_some());
}
