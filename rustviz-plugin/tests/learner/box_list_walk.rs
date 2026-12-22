enum List {
    Cons(String, Box<List>),
    Nil,
}
use List::{Cons, Nil};

fn main() {
    let list = Cons(String::from("a"), Box::new(Cons(String::from("b"), Box::new(Nil))));
    let mut current = &list;
    let mut seen = 0;
    while let Cons(name, next) = current {
        println!("{name}");
        seen += 1;
        current = next;
    }
    println!("{seen}");
    drop(list);
}
