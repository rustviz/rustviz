#![allow(static_mut_refs)]
static mut COUNTER: i32 = 0;
fn use_mut(_: &mut i32) {}
fn use_shared(_: &i32) {}
fn borrowed() {
    let r = unsafe { &mut COUNTER };
    use_mut(r);
}
fn shared() {
    let r = unsafe { &COUNTER };
    use_shared(r);
}
fn ordinary() {
    let mut count = 0;
    let r = &mut count;
    use_mut(r);
}
