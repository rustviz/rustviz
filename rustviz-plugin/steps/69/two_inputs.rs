fn two(x: &String, y: &String) {}

fn straight(a: String) {
    let p = &a; let q = &a;
    two(p, q);
}

fn inside(c: bool, a: String) {
    if c {
        let p = &a; let q = &a;
        two(q, p);
    } else {
        two(&a, &a);
    }
}

fn copied(a: String) {
    let p = &a;
    let q = p;
    two(p, q);
}

fn exchange(c: bool, a: String) {
    let p = &a;
    let q = &a;
    let x;
    let y;
    if c {
        x = p;
        y = q;
    } else {
        x = q;
        y = p;
    }
    two(x, y);
}

fn sometimes(c: bool, a: String, b: String) {
    let p = &a;
    let q = if c { &a } else { &b };
    two(p, q);
}

fn split(a: String) {
    let p = &a;
    two(&a,
        p);
}

fn many(a: String) {
    let p = &a; let q = &a;
    four(p, q, q, p);
    four(&a, &a,
         &a, &a);
}

fn four(a: &String, b: &String, c: &String, d: &String) {}
