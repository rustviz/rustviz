fn direct(mut x: String, mut y: String, z: String) {
    x = y; y = z;
    drop((x, y));
}
fn alternative(mut a: String, mut b: String, c: bool) {
    if c { a = b; } else { b = a; }
}
fn replacement(mut u: String, mut v: String) {
    (u, v) = (String::new(), u);
    drop((u, v));
}
fn halfway(mut r: String, t: String) {
    let s = (r, { r = t; r.len() });
    drop((r, s));
}
fn twice(mut i: String, mut j: String) {
    (i, j) = (j, i); (i, j) = (j, i);
    drop((i, j));
}
fn none(mut e: String) {
    e = e;
    drop(e);
}
fn single(mut f: String, mut g: String) {
    f = { let h = g; g = f; h };
    drop((f, g));
}
fn self_copy(mut h:(usize,usize)) {
    h = (h.1,h.0);
    drop(h);
}
