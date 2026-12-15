use std::cell::Cell;
fn main() {
    let s = Cell::new(1);
    let view = &s;
    s.set(3);
    assert_eq!(view.get(), 3);
}
