use std::cell::Cell;
fn f(c: &mut Cell<i32>) -> i32 {
    let r = &*c;
    c.set(5);
    r.get()
}
