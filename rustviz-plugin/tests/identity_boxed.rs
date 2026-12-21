fn main() {
    let a = 1;
    let b = 2;
    let mut x = Box::new(&a);
    *x = &b;
    let r = *x;
    assert!(std::ptr::eq(r, &b));
    drop(x);
}
