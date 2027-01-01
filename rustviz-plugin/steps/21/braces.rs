#![allow(unused, unused_parens)]
fn take(s: String) {}

fn ready(c: bool, x: String) {
    if {
        let left = 1;
        let right = 2;
        c
    } {
        take(x);
    }
    ()
}

fn second(a: bool, b: bool, text: String) {
    if a {
        take(text);
    } else if { let i: i32; let j: i32; let rest = text; b } {
        let ok = b;
    }
}

fn one_of(c: bool, a: String, b: String) {
    match { let x = a; let y = b; c } {
        true => {}
        false => {}
    }
}

fn together(c: bool) {
    if true { if c {} }
}

fn grouped(c: bool) {
    (if c {})
    ;
    ()
}
