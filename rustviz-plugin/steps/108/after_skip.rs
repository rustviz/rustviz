#![allow(unused)]

fn nested(m: bool, n: bool, mut e: i32) {
    let q = &e; if m { if n { println!("{q}"); } println!("end"); } else { println!("{q}"); }
}

fn big<'a>(a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 {
    if *a > *b { a } else { b }
}

fn selected(c: bool, mut a: i32, mut b: i32) {
    let r = big(&mut a, &mut b); if c { *r = 3; } a = 1; b = 2;
}

fn still_needed(c: bool, mut text: String) {
    let r = &mut text; if c { r.push('!'); } r.push('?');
}
