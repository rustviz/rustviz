fn reversed(c: bool, mut a: i32, mut b: i32) {
    let p;
    let q;
    let r;
    if c {
        p = &mut a;
        q = &mut *p;
        r = &mut *q;
    } else {
        q = &mut b;
        p = &mut *q;
        r = &mut *p;
    }
    *r += 1;
}

fn parallel(c: bool, a: i32, b: i32) {
    let p;
    let q;
    if c {
        p = &a;
        q = &b;
    } else {
        q = &b;
        p = &a;
    }
    pair(p, q);
}

fn duplicate(c: bool, a: i32) {
    let p;
    let q;
    if c {
        p = &a;
        q = &a;
    } else {
        q = &a;
        p = &a;
    }
    pair(p, q);
}

fn common(c: bool, d: bool, a: i32) {
    let mut p = &a;
    if c {
        p = &a;
    }
    if d {
        pair(p, p);
    }
    pair(p, p);
}

fn pair(x: &i32, y: &i32) {}
