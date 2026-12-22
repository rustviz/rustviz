struct Node {
    value: i32,
    next: Option<Box<Node>>,
}

fn main() {
    let mut head: Option<Box<Node>> = None;
    for value in 1..4 {
        let node = Node { value, next: head };
        head = Some(Box::new(node));
    }
    let mut total = 0;
    while let Some(node) = head {
        total += node.value;
        head = node.next;
    }
    println!("total {}", total);
}
