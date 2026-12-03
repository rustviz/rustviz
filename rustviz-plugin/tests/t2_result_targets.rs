// T2: call results with no arrow of their own keep their teaching fact
// on an identified mark, and call results drawn as arrows say where in
// their destination they go.
use std::rc::Rc;

enum Addr {
    V4(u8),
    V6(String),
}

enum List {
    Cons(i32, Box<List>),
    Nil,
}

use List::{Cons, Nil};

fn apply<F: Fn(i32) -> i32>(f: F) -> i32 {
    f(1)
}

fn main() {
    let home = Addr::V4(1);
    let ip = Addr::V6(String::from("::1"));
    let list = Cons(1, Box::new(Cons(2, Box::new(Nil))));
    let a = Rc::new(5);
    let b = Rc::clone(&a);
    let v = vec![1, 2];
    let s = format!("{}-{}", v[0], b);
    let k = 10;
    let r = apply(|x| x + k);
    let _all = (home, ip, list, a, s, r);
}
