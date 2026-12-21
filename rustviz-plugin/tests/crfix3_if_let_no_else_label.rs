// D71.3: an `if let` with no `else` has no Else path and no boolean
// condition: when list doesn't match Cons, nothing runs and nothing is
// moved out. Say "If the pattern doesn't match".
enum List { Cons(i32, Box<List>), Nil }
use List::{Cons, Nil};
fn main() {
    let list = Cons(1, Box::new(Cons(2, Box::new(Nil))));
    if let Cons(x, rest) = list {
        println!("{}", x);
        drop(rest);
    }
}
