fn second(mut a: i32) {
    let mut p = &mut a;
    p = &mut a;
    *p += 1;
}

fn same_arm(c: bool, mut a: i32) {
    let mut p = &mut a;
    if c {
        p = &mut a;
    }
    *p += 1;
}

fn used_twice(c: bool, mut a: i32, mut b: i32) {
    let mut p = if c { &mut a } else { &mut b };
    p = &mut b;
    *p += 1;
}

fn one_row(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    a = 2; p = &mut b;
    *p = a;
}

fn another_edge(c: bool, mut a: i32, mut b: i32) {
    let mut p = &mut a;
    p = if c { &mut a } else { &mut b };
    *p += 1;
}
