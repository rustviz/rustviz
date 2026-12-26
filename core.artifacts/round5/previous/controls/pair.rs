struct Pair {
    a: String,
    b: String,
}
fn turn(mut p: Pair) {
    p = Pair { b: p.a, a: p.b };
    drop(p);
}
fn mixed(mut q: (i32, i32), z: i32) {
    q = (q.1, z);
    drop(q);
}
fn two_ways(mut x: String, mut y: String, c: bool) {
    (x, y) = if c { (y, x) } else { (x, y) };
    drop((x, y));
}
fn new_old(mut r: i32, mut s: i32) {
    (r, s) = (0, r);
    drop((r, s));
}
