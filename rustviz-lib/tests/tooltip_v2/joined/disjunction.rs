fn run(a: bool, b: bool, mut x: (String,u32), mut y: (String,u32)) {
    let mut r = &mut x.0;
    if b || a {
        r.push_str("ok");
        r = &mut y.0;
    }
    if a == b { r.push('b'); }
    r.clear();
    drop((x, y));
}
