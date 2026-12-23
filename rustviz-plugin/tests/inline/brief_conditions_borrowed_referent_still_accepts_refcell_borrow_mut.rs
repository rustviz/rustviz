use std::cell::RefCell;
fn f(c: &mut RefCell<String>) {
    let r = &*c;
    c.borrow_mut().clear();
    drop(r);
}
