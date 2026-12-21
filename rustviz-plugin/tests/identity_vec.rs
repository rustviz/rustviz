fn main() {
    let a = 1;
    let b = 2;
    let mut x = vec![&a];
    x[0] = &b;
    let r = x[0];
    assert!(std::ptr::eq(r, &b));
}
