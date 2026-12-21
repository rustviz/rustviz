// shape: cxrt1: a tuple field behind a borrowed RefMut guard.
// Found by cxfix1 (F4 sibling); MIR auto-dereferences the guard reference before its tuple field.
use std::cell::{RefCell, RefMut};
fn append(writable: &mut RefMut<'_, (String, String)>) {
    writable.0.push('!');
}
pub fn demo() -> String {
    let cell = RefCell::new((String::from("a"), String::from("b")));
    append(&mut cell.borrow_mut());
    cell.into_inner().0
}
