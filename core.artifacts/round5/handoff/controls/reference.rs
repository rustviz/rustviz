fn swap<'a>(mut x: &'a mut String, mut y: &'a mut String) {
    (x, y) = (y, x);
    x.clear(); y.clear();
}
fn copy<'a>(mut u: &'a String, mut v: &'a String) {
    (u, v) = (v, u);
    drop((u, v));
}
fn plain<'a>(mut a: &'a mut String, mut b: &'a mut String, c: &'a mut String) {
    a = b;
    b = c;
    a.clear();
    b.clear();
}
fn inferred(mut p: String, mut q: String) {
    let mut r = &mut p;
    let mut s = &mut q;
    (r, s) = (s, r);
    r.clear();
    s.clear();
}
