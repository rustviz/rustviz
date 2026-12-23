use std::cell::Cell;
struct S { n: Cell<i32> }
fn f(s: S) -> i32 {
    let r = &s.n;
    s.n.set(5);
    r.get()
}
