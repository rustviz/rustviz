fn add(x: &mut i32, n: i32) { *x += n; }
fn see(x: &i32, n: i32) {}

fn which(mut a: i32, mut b: i32, mut t: i32) {
    let mut p = &mut a;
    add(p, {
        let mut p = &mut t;
        p = &mut b;
        1
    });
    add(p, { p = &mut b; 2 });
    p = &mut b;
}

fn explicit(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    add(&mut *p, { p = &mut b; 2 });
}

fn reader(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    see(&*p, { p = &mut b; 1 });
}

fn two_calls(mut a: i32, mut b: i32, mut t: i32) {
    let mut p = &mut a;
    see(p, { add(&mut t, { p = &mut b; 1 }); 2 });
}

fn receiver(c: bool, mut a: String, mut b: String) {
    let mut p = &mut a;
    if c {
        (*p).push({ p = &mut b; 'x' });
    }
}

fn another(mut a: i32, mut b: i32, mut t: i32) {
    let mut p = &mut a;
    let mut q = &mut t;
    add(p, { q = &mut b; 2 });
    let n = *p + *q;
}

fn shadow(mut a: i32, mut b: i32, mut t: i32) {
    let mut p = &mut a;
    add(p, {
        let mut p = &mut t;
        p = &mut b;
        *p
    });
}

fn saved(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    let q = &*p;
    see(q, { p = &mut b; 1 });
    let n = *p;
}
