fn read(x: &String) {}
fn answer(c: bool, inner: bool, mut a: String, b: String, d: String) {
    let p = &a;
    let r;
    let t;
    if c {
        r = p;
        t = p;
    } else {
        r = &b;
        read(p);
        t = &d;
        if inner {
            // Try read(r) here.
        } else {
            a = String::new();
        }
    }
    read(t);
}
