// The operator, the method called by name and the boolean test
// have distinct written sites even on one line.
use std::ops::{AddAssign, Deref};

fn try_take(s: Option<String>) -> Option<usize> {
    let word = s?;
    Some(word.len())
}

fn main() {
    let mut a = String::from("a");
    let b = String::from("b");
    a += &b;
    a.add_assign("!");
    let mut words = vec![a, b];
    words[0] = String::new();
    let same = words[0] == words[1];
    let s = &words[1];
    let view = &**s;
    let also = s.deref();
    println!("{:?}", (same, view, also, try_take(Some(s.clone()))));
}
