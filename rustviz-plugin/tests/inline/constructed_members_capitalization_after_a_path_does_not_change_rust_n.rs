struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
fn f(ready: bool) {
    if ready {
        let choice = Some(Guard(3));
        drop(choice);
    }
}
