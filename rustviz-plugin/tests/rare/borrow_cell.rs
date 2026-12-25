// "You can only read c or borrow it immutably here."
// Setting the Cell borrows its binding immutably. The contents
// can still change, while reassignment of c would break the loan.
use std::cell::Cell;
fn main() {
    let c = Cell::new(1);
    let r = &c;
    c.set(2);
    let seen = r.get();
    let _ = seen;
}
