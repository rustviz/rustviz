// shape: cxrt1: weak try unwrap.
// Found by cxrt1 (p30_weak_try_unwrap); rustc witnesses reproduced by cxfix1.
use std::rc::Rc;
pub fn demo() -> String {
    let strong = Rc::new(String::from("value"));
    let weak = Rc::downgrade(&strong);
    let owned = Rc::try_unwrap(strong).unwrap();
    let missing = weak.upgrade();
    assert!(missing.is_none());
    drop(missing);
    drop(weak);
    owned
}
