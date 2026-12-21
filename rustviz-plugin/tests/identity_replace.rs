fn main() {
    let a = 1;
    let b = 2;
    let mut x = (&a,);
    let old = std::mem::replace(&mut x.0, &b);
    assert!(std::ptr::eq(old, &a));
    let r = x.0;
    assert!(std::ptr::eq(r, &b));
}
