enum List {
    Cons(i32, Box<List>),
    Nil,
}
use List::{Cons, Nil};

fn sum(list: &List) -> i32 {
    match list {
        Cons(value, rest) => value + sum(rest),
        Nil => 0,
    }
}

fn main() {
    let tail = Cons(2, Box::new(Nil));
    let list = Cons(1, Box::new(tail));
    println!("{}", sum(&list));
    if let Cons(head, rest) = list {
        println!("{head}, then {}", sum(&rest));
    }
}
