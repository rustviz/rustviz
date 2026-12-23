struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
struct Pair { a: Guard, b: Guard }
fn f() {
    let p = Pair { b: Guard(2), a: Guard(1) };
    drop(p.a);
    drop(p.b);
}
