fn main() {
    let a = 1;
    let b = 2;
    let x = (&a, &b);
    let y = x;
    let r = y.1;
    assert!(std::ptr::eq(r, &b));
}
