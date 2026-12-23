fn pair(a: &[u8], b: &[u8]) { let _ = (a, b); }
fn pass(a: &[u8]) { let _ = a; }
fn contrast(flag: bool) {
    let x = [1u8, 2];
    let y = [3u8, 4];
    pair(&x, &y);
    let saved: &[u8] = &x;
    pass(saved);
    pass(&y[..]);
    pass(if flag { &x } else { &y });
    let _: &[u8] = &y as &[u8];
}
