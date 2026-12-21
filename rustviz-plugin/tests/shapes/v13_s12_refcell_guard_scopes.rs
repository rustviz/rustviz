// shape: smart pointers: RefCell borrow guards in nested scopes.
// Found by ver13 (probes/shapes/s12_refcell_guard_scopes.rs); class CR24.
use std::cell::RefCell;

fn main() {
    let cell = RefCell::new(vec![1]);
    {
        let mut g = cell.borrow_mut();
        g.push(2);
    }
    let r = cell.borrow();
    println!("{}", r.len());
}
