unsafe extern "C-unwind" {
    fn leave() -> !;
}
pub fn example(ok: bool) {
    let value = String::new();
    if ok {
        unsafe { leave() }
    }
    drop(value);
}
