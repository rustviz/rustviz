fn main() {
    let a = 1;
    let b = 2;
    let mut x = Some(&a);
    let old = x.take().unwrap();
    assert!(std::ptr::eq(old, &a));
    x = Some(&b);
    let r = x.unwrap();
    assert!(std::ptr::eq(r, &b));
}
