fn main() {
    let a = 1;
    let b = 2;
    let mut x = &a;
    let mut first = true;
    while first {
        x = &b;
        first = false;
        continue;
    }
    let r = x;
    assert!(std::ptr::eq(r, &b));
}
