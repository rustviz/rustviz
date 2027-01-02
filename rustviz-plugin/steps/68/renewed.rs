fn several(mut a: i32, mut b: i32, mut c: i32) {
    let mut p = &a;
    a += 1;
    p = &b;
    b += 1;
    p = &c;
    c += 1;
    p = &a;
    println!("{p}");
}

fn replaced(k: bool, mut a: i32, mut b: i32, mut c: i32) {
    let mut p = &a;
    a += 1;
    p = &b;
    b += 2;
    if k {
        p = &c;
        c += 3;
    }
    p = &a;
    println!("{p}");
}

fn twice(k: bool, a: i32, b: i32, c: i32) {
    let mut p = &a;
    if k {
        p = &b;
    } else {
        p = &c;
    }
    println!("{p}");
}

fn self_copy(a: i32) {
    let mut p = &a;
    p = p;
    println!("{p}");
}
