fn read(n: &i32) {}

fn two(k: bool, c: bool, mut a: i32, b: i32, z: i32) {
    let mut p = &a;
    let t;
    if k {
        t = p;
    } else {
        t = &z;
        if c {
            p = &b;
            read(t);
            a += 1;
        }
    }
    // read(p);
}

fn one(mut a: i32, b: i32) {
    let mut p = &a;
    let t = p;
    p = &b;
    read(t);
    a += 1;
    // read(p);
}
