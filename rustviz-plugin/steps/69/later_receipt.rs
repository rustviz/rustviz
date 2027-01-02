fn choose(c: bool, a: i32, b: i32) {
    let mut p = &a;
    if c {
        p = (
            &b
        );
    }
    let n = *p;
}

fn change(a: i32, b: i32) {
    let mut p = &a;
    let before = *p;
    p = (
        &b
    );
    let after = *p;
}

fn pass(c: bool, mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let q = &mut b;
    if c {
        p = (
            q
        );
    }
    *p += 1;
}

fn read(c: bool, a: i32, b: i32) {
    let mut p = &a;
    let q = &b;
    if c {
        p = (
            q
        );
    }
    let n = *p;
}
