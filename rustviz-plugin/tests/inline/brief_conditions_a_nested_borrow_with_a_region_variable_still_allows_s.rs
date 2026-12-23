use std::cell::Cell;
struct Nested<'a> {
    c: Box<Box<Box<Box<Box<Box<Box<Box<Box<&'a Cell<i32>>>>>>>>>>,
}
fn f(x: Nested<'_>) -> i32 {
    let r = &x;
    x.c.set(6);
    r.c.get()
}
