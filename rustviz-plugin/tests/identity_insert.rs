fn main() {
    let a = 1;
    let b = 2;
    let mut x = Some(&a);
    let r = *x.insert(&b);
    assert!(std::ptr::eq(r, &b));
}
