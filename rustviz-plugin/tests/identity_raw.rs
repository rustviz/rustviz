fn main() {
    let a = 1;
    let b = 2;
    let mut x = &a;
    let p = &raw mut x;
    unsafe { *std::hint::black_box(p) = &b; }
    let r = x;
    assert!(std::ptr::eq(r, &b));
}
