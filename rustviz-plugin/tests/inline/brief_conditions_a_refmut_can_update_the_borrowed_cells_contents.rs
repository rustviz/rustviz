use std::cell::RefCell;
fn main() {
    let cell = RefCell::new(vec![1, 2]);
    let mut guard = cell.borrow_mut();
    guard.push(3);
    drop(guard);
    let view = cell.borrow();
    println!("{}", view.len());
}
