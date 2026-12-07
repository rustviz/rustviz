// shape: traits: a trait default method, inline mod, nested fn, async fn and nested closures in one program.
// Found by crtri (probes/src/n08_omitted.rs); class CR17.
trait Tr { fn def(&self) { let s = String::from("t"); let r = &s; let _ = r.len(); } }
struct U;
impl Tr for U {}
mod sub { pub fn sub_fn() { let s = String::from("m"); let r = &s; let _ = r.len(); } }
async fn af() { let s = String::from("a"); let r = &s; let _ = r.len(); }
fn main() {
    fn inner() { let s = String::from("i"); let r = &s; let _ = r.len(); }
    inner();
    sub::sub_fn();
    U.def();
    let _f = af();
    let outer = || { let inner_c = || { let s = String::from("c"); let r = &s; let _ = r.len(); }; inner_c(); };
    outer();
}
