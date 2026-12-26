// A return target belongs to the invocation in this body. The two
// callees have the same body, but callers see different signatures.
fn stop(_: &String) -> ! { panic!() }
fn unit(_: &String) { panic!() }

pub fn direct(s: String, t: String, b: bool) {
    if b { stop(&s); }
    drop(t);
}
pub fn returns(s: String, t: String, b: bool) {
    if b { unit(&s); }
    drop(t);
}
pub fn reference(f: fn(&String) -> !, s: String) {
    f(&s);
}
pub fn message(b: bool, mut s: String) {
    let r = &mut s;
    assert!(b, "{s}");
    r.clear();
}
pub fn nested(s: String) {
    assert!(s.is_empty(), "{s}");
    println!("{s}");
}
