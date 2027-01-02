#![allow(unused)]
enum Mark { A, B, C, D, E, F, G, H, I }
fn may(n: i32) {}

fn edge(n: u8) {
    match n {
        0 | 1 | 2 | 3 | 4 | 5 | 6 => (),
        _ => (),
    }
}

fn nine(n: u8) {
    match n {
        0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 => (),
        _ => (),
    }
}

fn wide(c: Mark) {
    if let Mark::A|Mark::B|Mark::C|Mark::D|Mark::E|Mark::F|Mark::G|Mark::H=c {}
}

fn expanded(c: u8) {
    match c {
        0..=9 | 10..=19 | 20..=29 | 30..=39 | 40..=49 | 50..=59 => (),
        _ => (),
    }
}

fn four(c: u8) {
    if let 1|2|3=c { may(0); }
    if let 1|2|3=c { may(1); }
    if let 1|2|3=c { may(2); }
}

fn extra(c: u8) {
    if let 1|2|3=c { may(0); }
    if let 1|2|3=c { may(1); }
    if let 1|2|3|4=c { may(2); }
}

fn duplicate(c: u8) {
    match c {
        b'a' | 97 => may(1),
        _ => (),
    }
}

fn inside(c: u8) {
    match c {
        0..10 => (),
        2 | 13 => may(4),
        _ => (),
    }
}

fn letters(c: Mark) {
    match c {
        Mark::A | Mark::B => (),
        Mark::B | Mark::C => (),
        _ => (),
    }
}

fn hidden(c: u8) {
    match c {
        0..=9 | 10..=255 => (),
        _ => (),
    }
}

fn twice(c: u8) {
    match c {
        (0..=5 | 9) | (12 | 8) => (),
        _ => (),
    }
}

fn nested_some(x: Option<u8>) {
    match x {
        Some(0 | 1) => (),
        _ => (),
    }
}

fn after(n: i32) {
    if let 1 | 2 = n {
        may(n);
    }
}
