fn main() {
    let a = 1;
    let b = 2;
    let mut x = &a;
    if std::hint::black_box(false) { return; }
    let mut change = || x = &b;
    change();
    let r = x;
    assert!(std::ptr::eq(r, &b));
}
