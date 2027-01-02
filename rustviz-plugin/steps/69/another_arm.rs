fn read(x: &String) {}

fn changed(first: bool, c: bool, inner: bool, mut a: String, b: String, d: String) {
    let mut p = &a;
    if first { p = &b; }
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
            // Try read(p) here.
        } else {
            a = String::new();
        }
    }
    read(t);
}

fn earlier(first: bool, c: bool, n: u8, last: bool, mut a: String, b: String, d: String) {
    let p = if first { &a } else { &b };
    let r;
    let t;
    if c {
        r = p;
        t = p;
    } else {
        r = &b;
        read(p);
        t = &d;
        match n {
            0 => {
                // Try read(r) here.
            }
            1 => {}
            _ => {
                if last { let gone = a; }
            }
        }
    }
    read(t);
}

fn every(first: bool, c: bool, inner: bool, last: bool, mut a: String, b: String, d: String) {
    let p = &a;
    if first { read(&b); }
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
            if last { a = String::new(); }
        }
    }
    read(t);
}
