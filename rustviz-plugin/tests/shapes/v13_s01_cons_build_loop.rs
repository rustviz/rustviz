// shape: recursion: a cons list built in a for loop, then walked with while let and a cursor.
// Found by ver13 (probes/shapes/s01_cons_build_loop.rs); class #2018, #2025, #2026.
enum List {
    Cons(i32, Box<List>),
    Nil,
}
use List::{Cons, Nil};

fn main() {
    let mut list = Nil;
    for i in 0..3 {
        list = Cons(i, Box::new(list));
    }
    let mut sum = 0;
    let mut cur = &list;
    while let Cons(v, next) = cur {
        sum += *v;
        cur = next;
    }
    println!("{sum}");
}
