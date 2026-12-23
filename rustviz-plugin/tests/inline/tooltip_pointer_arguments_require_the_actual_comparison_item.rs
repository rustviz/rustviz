mod ptr {
    pub fn eq(_: *const i32, _: *const i32) -> bool { false }
}
fn main() {
    let x = 1;
    let y = 2;
    assert!(!ptr::eq(&x, &y));
}
