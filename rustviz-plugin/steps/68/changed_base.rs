fn new_address(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let q = &mut *p;
    p = &mut b;
    *q += 1;
    *p += 2;
}

fn maybe(c: bool, mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let q = &mut *p;
    if c {
        p = &mut b;
    }
    *q += 1;
    *p += 2;
}

fn transfer(c: bool, mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let mut q = &mut b;
    if c {
        let old = p;
        p = q;
        q = old;
    }
    *p += 1;
    *q += 2;
}

fn previous(mut a: i32, mut b: i32, c: bool) {
    let mut p = &mut a;
    p = if c {
        let old = p;
        p = &mut b;
        *p += 1;
        old
    } else {
        p
    };
    *p += 2;
}
