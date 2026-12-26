struct K;
fn forced(p: (K, K, String), c: bool) {
    if c { drop(p.0); } else { drop(p.1); }
    drop(&p.2);
}
fn unnamed(p: (K, K, String), c: bool) {
    if c { drop(p.0); } else { drop(p.1); }
}
fn subset(p: (K, K, String), c: bool) {
    if c { drop(p.0); }
    drop(&p.2);
}
fn moved(p: (K, K, String)) {
    drop(p.0);
    drop(&p.2);
}
fn replace(mut p: (K, K, String)) {
    drop(p.0);
    p = (K, K, String::new());
    drop(&p.2);
}
