use std::cell::Cell;
fn f(x: Cell<i32>) -> i32 {
    let first = &x;
    let second = &x;
    let third = &x;
    x.set(6);
    first.get() + second.get() + third.get()
}
