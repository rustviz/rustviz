struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
fn f() {
    let bb = Box::new(Box::new((Guard(7), Guard(3))));
    drop(bb);
}
