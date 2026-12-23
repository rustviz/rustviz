use std::cell::Cell;
#[derive(Clone, Copy)]
struct Handle<'a>(&'a Cell<i32>);
fn f<T: Copy>(h: T, work: fn(T)) {
    let r = &h;
    work(h);
    work(*r);
}
fn example() {
    f(Handle(&Cell::new(0)), |alias| alias.0.set(1));
}
