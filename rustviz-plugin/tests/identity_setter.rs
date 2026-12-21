struct H<'a> { v: &'a i32 }
impl<'a> H<'a> { fn put(&mut self, v: &'a i32) { self.v = v; } }
fn main() {
    let a = 1;
    let b = 2;
    let mut x = H { v: &a };
    x.put(&b);
    let y = x;
    let r = y.v;
    assert!(std::ptr::eq(r, &b));
}
