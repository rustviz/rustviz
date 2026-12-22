fn run(a: bool, b: bool, mut x: String, mut y: String) {
    let mut r = &mut x;
    if a != b {
        r.truncate(1);
        r = &mut y;
    }
    if a || !b { r.push('b'); }
    r.clear();
    drop((x, y));
}
