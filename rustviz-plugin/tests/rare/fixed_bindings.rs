// "r isn’t mut, so you can’t reassign it or borrow it mutably."
// That allows writing *r. An immutable binding to a Cell also
// allows changing what is inside it via a shared borrow.
use std::cell::Cell;

fn main() {
    let mut v = vec![1];
    let r = &mut v;
    r.push(2);
    let shared = &*r;
    let mut replaceable = shared;
    let cell = Cell::new(1);
    cell.set(2);
    let another = vec![2];
    replaceable = &another;
    let _ = replaceable.len() + shared.len();
}
