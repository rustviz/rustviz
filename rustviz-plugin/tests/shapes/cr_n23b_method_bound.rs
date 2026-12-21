// shape: traits: the same lifetime bound on the method instead of the impl.
// Found by crtri (probes/src/n23b_method_bound.rs); class CR41.
struct H<'a> { r: &'a String }
impl<'a> H<'a> {
    fn set<'b: 'a>(&mut self, x: &'b String) { self.r = x; }
}
fn main() {
    let s = String::from("s");
    let t = String::from("t");
    let mut h = H { r: &s };
    h.set(&t);
    println!("{}", h.r);
}
