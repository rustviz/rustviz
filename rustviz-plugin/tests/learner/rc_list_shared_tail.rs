use std::rc::Rc;
enum List {
    Cons(i32, Rc<List>),
    Nil,
}
use List::{Cons, Nil};

fn main() {
    let shared = Rc::new(Cons(5, Rc::new(Nil)));
    let left = Cons(3, Rc::clone(&shared));
    {
        let right = Cons(4, Rc::clone(&shared));
        println!("inner {}", Rc::strong_count(&shared));
        if let Cons(n, _) = &right {
            println!("{n}");
        }
    }
    if let Cons(value, tail) = left {
        println!("{value} {}", Rc::strong_count(&tail));
    }
}
