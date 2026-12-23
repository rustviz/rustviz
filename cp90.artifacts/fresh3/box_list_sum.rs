enum List {
    Node(i32, Box<List>),
    Empty,
}

use List::{Empty, Node};

fn sum(list: &List) -> i32 {
    match list {
        Node(value, rest) => value + sum(rest),
        Empty => 0,
    }
}

fn main() {
    let tail = Node(3, Box::new(Empty));
    let middle = Node(2, Box::new(tail));
    let list = Node(1, Box::new(middle));
    println!("The sum is {}", sum(&list));
}
