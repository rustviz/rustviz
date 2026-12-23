use std::cell::{Ref, RefCell};
struct Reader<'a> { guard: Ref<'a, String> }
fn main() {
    let cell = RefCell::new(String::from("data"));
    let r = Reader { guard: cell.borrow() };
    let _len = r.guard.len();
    drop(r);
    cell.borrow_mut().push('!');
}
