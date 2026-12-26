//! Cases where separate marks, tips, and underlines can be placed
//! correctly while what the words identify still needs a distinction.
fn later(mut a: String, mut b: String) {
    let mut s = &mut a;
    let h = s;
    s = &mut b;
    drop(h);
}
fn gaps(c: bool) {
    let mut x;
    let r = if c { x = 1; &x } else { &0 };
    drop(r);
    x = 1;
    let last = 2;
}
fn names(s: String) {
    let as_str = &s; let q = s.as_str();
    drop(q);
    drop(as_str);
}
struct P<'a>(&'a mut String, String);
fn partial(x: &mut String) {
    let r;
    {
        let p = P(x, String::new());
        r = &*p.0;
    }
    drop(r);
}
