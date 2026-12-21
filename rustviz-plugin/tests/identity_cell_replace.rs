fn main() {
    let a = 1;
    let b = 2;
    let x = std::cell::Cell::new(&a);
    let r = x.replace(&b);
    assert!(std::ptr::eq(r, &a));
}
