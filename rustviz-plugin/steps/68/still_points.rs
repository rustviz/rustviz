fn earlier(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let q = p;
    *q += 1;
    p = &mut b;
    *p += 1;
    println!("{a} {b}");
    // *q += 1;
}

fn later(c: bool, mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let q = p;
    *q += 1;
    if c {
        p = &mut b;
        *p += 1;
    }
    println!("{b} {a}");
    // *q += 1;
}
