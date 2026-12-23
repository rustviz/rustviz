struct D(u8);
impl Drop for D { fn drop(&mut self) {} }
struct Wrap { data: (D, D) }
fn f() {
    let item = Wrap { data: (D(3), D(4)) };
    let pair = ((D(5),), (D(6),));
    drop(item);
    drop(pair);
}
