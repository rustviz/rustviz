struct H<'a> { v: &'a i32, w: &'a i32 }
impl<'a> H<'a> {
    fn put(&mut self, v: &'a i32) { self.v = v; }
    fn other(&self) -> &'a i32 { self.w }
}
fn main() {
    let a = 1;
    let b = 2;
    let mut h = H { v: &a, w: &b };
    h.put(h.other());
    let r = h.v;
    assert!(std::ptr::eq(r, &b));
}
