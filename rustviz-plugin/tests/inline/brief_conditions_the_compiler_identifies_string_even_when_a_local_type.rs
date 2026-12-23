use std::cell::Cell;
struct String(Cell<i32>);
fn read(x: String) -> i32 {
    let r = &x;
    x.0.set(7);
    r.0.get()
}
fn size(s: std::string::String) -> usize {
    let text = &s;
    s.len() + text.len()
}
