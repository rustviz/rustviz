fn together(mut x: String, mut y: String) {
    (x, y) = (y, x);
    drop((x, y));
}
fn copy_both(mut a: i32, mut b: i32) {
    (a, b) = (b, a);
    drop((a, b));
}
fn rotate(mut i: String, mut j: String, mut k: String) {
    (i, j, k) = (k, i, j);
    drop((i, j, k));
}
fn written(mut p: String, mut q: String) {
    let tmp = q; q = p; p = tmp;
    drop((p, q));
}
fn chain(mut s: String, t: String, mut v: String) {
    (s, v) = (t, s);
    drop((s, v));
}
fn tall(mut c: String, mut d: String) {
    (c,
     d) =
        (d,
         c);
    drop((c, d));
}
fn looped(mut m: String, mut n: String) {
    for _ in 0..3 {
        (m, n) = (n, m);
    }
    drop((m, n));
}
