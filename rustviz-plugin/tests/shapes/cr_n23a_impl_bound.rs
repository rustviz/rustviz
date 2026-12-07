// shape: traits: a lifetime bound on the impl ('b: 'a) storing a reference in self.
// Found by crtri (probes/src/n23a_impl_bound.rs); class CR41.
struct H<'a> { r: &'a String }
impl<'a, 'b: 'a> H<'a> {
    fn set(&mut self, x: &'b String) { self.r = x; }
}
fn main() {
    let s = String::from("s");
    let t = String::from("t");
    let mut h = H { r: &s };
    h.set(&t);
    println!("{}", h.r);
}
