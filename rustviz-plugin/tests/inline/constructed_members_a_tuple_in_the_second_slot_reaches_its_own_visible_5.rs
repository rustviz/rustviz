#[derive(Clone,Copy)]
struct Light(u8);
struct Heavy(u8);
impl Drop for Heavy { fn drop(&mut self) {} }
fn f() {
    let pair = (Light(1), Heavy(2));
    drop(pair.1);
    let _ = pair.0;
}
