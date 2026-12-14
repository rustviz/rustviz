fn main() {
    let a = 1;
    let b = 2;
    let x = std::cell::Cell::new(&a);
    x.set(&b);
    let r = x.get();
    assert!(std::ptr::eq(r, &b));
}
