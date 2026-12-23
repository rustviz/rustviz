// The guard must drop before the else block borrows the cell again.
use std::cell::RefCell;

fn maybe_push(cell: &RefCell<Vec<usize>>) -> usize {
    if let Some(&first) = cell.borrow().first() {
        first
    } else {
        let mut insert = || cell.borrow_mut().push(7);
        insert();
        7
    }
}

fn main() {
    let c = RefCell::new(Vec::new());
    let _ = maybe_push(&c);
}
