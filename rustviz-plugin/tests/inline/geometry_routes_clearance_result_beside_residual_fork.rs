// combo: let_else + temp_scrutinee + rc_refcell: a temporary Ref guard in a let-else scrutinee drops before the else block runs, allowing borrow_mut inside else
use std::cell::RefCell;

fn first_len_or_seed(cell: &RefCell<Vec<String>>) -> usize {
    let Some(n) = cell.borrow().first().map(|s| s.len()) else {
        cell.borrow_mut().push(String::from("seed"));
        return 0;
    };
    n
}

fn main() {
    let c = RefCell::new(Vec::new());
    let _ = first_len_or_seed(&c);
}
