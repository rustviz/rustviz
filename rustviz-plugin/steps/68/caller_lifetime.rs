fn incoming(mut p: &mut i32, mut y: i32) {
    let mut q = p;
    let r = &mut *q;
    *r += 1;
    p = q;
    *p += 1;
}

fn shorter(p: &mut i32, mut y: i32) {
    let mut q = p;
    let r = &mut *q;
    *r += 1;
    *q += 1;
}

fn another_arm(c: bool, mut p: &mut i32, mut y: i32) {
    let mut q = p;
    if c {
        p = q;
        *p += 1;
    } else {
        let r = &mut *q;
        *r += 1;
    }
}

fn longer(c: bool, mut p: &mut i32) {
    let r = &mut *p;
    if c {
        p = r;
    }
    let i = 2;
}

fn same(mut p: &mut i32) {
    p = &mut *p;
    *p += 1;
}
