struct Node {
    name: String,
    next: Option<Box<Node>>,
}

fn print_list(first: &Node) {
    let mut current = first;
    println!("{}", current.name);
    while let Some(next) = &current.next {
        println!("{}", next.name);
        current = next;
    }
}

fn main() {
    let third = Node { name: String::from("Rome"), next: None };
    let second = Node { name: String::from("Paris"), next: Some(Box::new(third)) };
    let first = Node { name: String::from("Berlin"), next: Some(Box::new(second)) };
    print_list(&first);

    let start = first.name;
    println!("The trip starts in {}", start);
}
