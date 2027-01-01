#![allow(unused)]

fn step(north: bool, row: &mut i32) {
    if north {
        *row += 1;
    } else {
        *row -= 1;
    }
}

fn reset(c: bool, mut n: i32) {
    let p = &mut n;
    if c {
        *p = 0;
    }
    n += 1;
}

fn level(level: u8, mut n: i32) {
    let p = &mut n;
    match level {
        0 => *p = 0,
        1 => *p += 1,
        _ => {
            n += 2;
        }
    }
    println!("{n}");
}

fn new_text(c: bool, destination: &mut String, text: String) {
    if c {
        *destination = text;
    } else {
        *destination = String::new();
    }
}

fn local(c: bool, mut n: i32) {
    if c {
        let p = &mut n;
        *p += 1;
    }
    let p = &mut n;
    let q = *p;
    let n = q;
}
