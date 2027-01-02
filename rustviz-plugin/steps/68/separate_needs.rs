fn one(c: bool, a: i32, b: i32) {
    let p = if c { &a } else { &b };
    let q = p;
    both(p, q);
}

fn both_arms(c: bool, a: i32, b: i32) {
    let p;
    let q;
    if c {
        p = &a;
        q = &b;
    } else {
        p = &b;
        q = &a;
    }
    both(p, q);
}

fn varying(c: bool, d: bool, a: i32, b: i32) {
    let p = if c { &a } else { &b };
    let q = if d { &a } else { &b };
    both(p, q);
}

fn both(p: &i32, q: &i32) {}

fn borrowed(c: bool, mut a: i32, mut b: i32) {
    let p = if c { &mut a } else { &mut b };
    let q = &mut *p;
    *q += 1;
    *p += 2;
}

fn waiting(c: bool, mut a: Vec<usize>, b: Vec<usize>, z: Vec<usize>) {
    let p = if c { &a } else { &b };
    let mut q = p;
    q = &z;
    a.push({
        let n = q.len() + p.len();
        n
    });
}
