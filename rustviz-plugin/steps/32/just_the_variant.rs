#![allow(unused)]
enum Shift { Morning, Night }
fn today() -> Shift { Shift::Morning }
fn number() -> Option<u8> { None }

fn by_name() {
    match today() {
        Shift::Morning => (),
        Shift::Night => (),
    }
}

fn by_test() {
    if let None = number() {
    }
}
