fn main() {
    let a = 1;
    let b = 2;
    let x = std::cell::Cell::new(&a);
    let p = x.as_ptr();
    unsafe { *p = &b; }
    let r = x.get();
    assert!(std::ptr::eq(r, &b));
}
