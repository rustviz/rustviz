// shape: fields: tuple-struct constructors called through fn values and through .map(R).
// Found by crtri (probes/src/n11_ctor_call.rs); class CR08.
struct W(String);
struct R<'a>(&'a String);
fn main() {
    let s = String::from("a");
    let f = W;
    let w = f(s);
    let t = String::from("b");
    let r = Some(&t).map(R);
    let g = R;
    let r2 = g(&w.0);
    println!("{} {}", r.is_some(), r2.0);
}
