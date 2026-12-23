use std::cell::Cell;
pub fn f() -> i32 {
    let c = Cell::new(1);
    let r = &c;
    c.set(2);
    r.get()
}
