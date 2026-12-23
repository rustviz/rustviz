use std::cell::Cell;
fn f(x: Box<Box<Box<Box<Box<Box<Box<Box<Box<Cell<i32>>>>>>>>>>) -> i32 {
    let r = &x;
    x.set(6);
    r.get()
}
