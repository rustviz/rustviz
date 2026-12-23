use std::cell::Cell;
#[derive(Clone, Copy)]
struct Handle<'a>(&'a Cell<i32>);
fn f(h: Handle<'_>) -> i32 {
    let r = &h;
    let duplicate = h;
    duplicate.0.set(1);
    r.0.get()
}
