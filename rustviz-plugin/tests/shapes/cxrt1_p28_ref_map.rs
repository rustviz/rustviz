// shape: cxrt1: ref map.
// Found by cxrt1 (p28_ref_map); rustc witnesses reproduced by cxfix1.
use std::cell::{RefCell, Ref};
pub fn demo() -> usize {
    let cell = RefCell::new((String::from("a"), String::from("bbb")));
    let whole = cell.borrow();
    let right = Ref::map(whole, |pair| &pair.1);
    let n = right.len();
    drop(right);
    let mut writable = cell.borrow_mut();
    writable.0.push('!');
    n + writable.0.len()
}
