fn last(c: bool, mut a: i32, mut b: i32) {
    let p = if c { &b } else { &a };
    pair(p, &a);
    a += 1;
    b += 1;
}

fn first(c: bool, mut a: i32, mut b: i32) {
    let p = if c { &b } else { &a };
    pair(&a, p);
    a += 1;
    b += 1;
}

fn pair(x: &i32, y: &i32) {}
