fn add(x: &mut i32, n: i32) { *x += n; }

fn during(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    add(p, { p = &mut b; 2 });
    let t = *p;
}

fn after(mut a: i32, mut b: i32) {
    let mut p = &mut a;
    add(p, 2);
    p = &mut b;
    let t = *p;
}
