use std::cell::RefCell;

fn check_both(a: &RefCell<Option<String>>, b: &RefCell<Option<String>>) -> usize {
    if let Some(x) = a.borrow().as_ref() && let Some(y) = b.borrow().as_ref() {
        x.len() + y.len()
    } else {
        *a.borrow_mut() = Some(String::from("reset"));
        0
    }
}
