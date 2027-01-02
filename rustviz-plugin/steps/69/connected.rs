fn change(c: bool, mut a: i32, b: i32) {
    let mut p = &a;
    let r = p;
    p = &b;
    if c {
        // Try reading *r here.
    } else {
        a = 2;
    }
    let n = *p;
}

fn several(first: bool, c: bool, mut a: i32, b: i32) {
    let mut p = if first { &a } else { &a };
    let r = p;
    p = &b;
    if c {
        // Try reading *r here.
    } else {
        let other = &mut a;
    }
    println!("{p}");
}
