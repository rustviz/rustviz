// shape: smart pointers: Rc<RefCell<..>> with two owners mutating through borrow_mut.
// Found by ver13 (probes/shapes/s13_rc_refcell_two_owners.rs).
use std::cell::RefCell;
use std::rc::Rc;

fn bump(c: &Rc<RefCell<i32>>) {
    *c.borrow_mut() += 1;
}

fn main() {
    let shared = Rc::new(RefCell::new(0));
    let other = Rc::clone(&shared);
    bump(&shared);
    bump(&other);
    drop(other);
    println!("{}", shared.borrow());
}
