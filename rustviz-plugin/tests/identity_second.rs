fn second<'a>(_: &'a i32, y: &'a i32) -> &'a i32 { y }
fn main() {
    let a = 1;
    let b = 2;
    let r = second(&a, &b);
    assert!(std::ptr::eq(r, &b));
}
