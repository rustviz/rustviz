#![allow(unused)]
fn update(n: u8, mut a: i32, mut b: i32, mut d: i32) {
    let p = match n {
        1 => &mut a,
        2 => &mut b,
        _ => &mut d,
    };
    *p = *p + 1;
    let count = *p;
    a = 0;
    b = 1;
    d = 2;
}

fn supplied(c: bool, mut a: i32, input: &mut i32) {
    let p = if c { input } else { &mut a };
    *p += 1;
}

fn words(n: u8, other: &str) {
    let name;
    name = match n {
        1 => "Mon",
        2 => "Tue",
        _ => other,
    };
    println!("{}", name);
}
