use std::cell::RefCell;
pub fn f(c: RefCell<Vec<i32>>) -> usize {
    let r = &c;
    c.borrow_mut().push(1);
    r.borrow().len()
}
