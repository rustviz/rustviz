// #2018 (crfix1 CR01): the Book's cons list (ch15-01) walked in a loop.
enum List { Cons(i32, Box<List>), Nil }
use List::{Cons, Nil};
fn main() {
    let mut list = Cons(1, Box::new(Cons(2, Box::new(Nil))));
    while let Cons(x, rest) = list {
        println!("{}", x);
        list = *rest;
    }
}
