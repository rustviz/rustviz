#![allow(unused)]

type Corners = ((i32, i32), (i32, i32));

fn width(c: Corners) -> i32 {
    c.1.0 - c.0.0
}

fn taller(c: &mut Corners) {
    c.1.1 += 1;
    (*c).0.1 = c.1.1;
}

fn describe(c: Corners) {
    println!("{} {}", c.0.1, c.1.0);
}

fn decimal(c: ((f64, f64), f64)) {
    let d = 0.1;
    let x = c.0.1;
    println!("{x} {d}");
}

fn colors(c: &mut Corners) {
    let a = &mut c.0.0;
    let b = &mut c.1.0;
    *a = *b;
}

fn stretch(c: Corners) -> i32 {
    c.0 /* left */ .1
}

fn ten(v: ((i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32),)) -> i32 {
    v.0.10
}

fn separated(c: Corners) -> i32 {
    c.0. 1
}
