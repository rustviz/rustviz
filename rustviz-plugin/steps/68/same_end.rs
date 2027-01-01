fn swap(c: bool, a: i32, b: i32) {
    let mut x = &a;
    let mut y = &b;
    if c {
        let old = x;
        x = y;
        y = old;
    }
    read(x);
    read(y);
}

fn leave(c: bool, d: bool, a: i32, b: i32) {
    let mut x = &a;
    let mut y = &b;
    if c {
        let old = x;
        x = y;
        y = old;
    }
    if d {
        read(x);
    }
}

fn late(c: bool, mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let q = &mut *p;
    if c {
        p = &mut b;
    }
    read(q);
    read(p);
}

fn read(x: &i32) {}
