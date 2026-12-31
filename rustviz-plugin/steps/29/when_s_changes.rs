#![allow(unused)]
fn ready(r: &u8) -> bool { true }

fn read_s(mut s: u8) {
    let r = &s;
    s = match s {
        0 => s,
        _ => 1,
    };
}

fn again(mut s: u8) {
    let r = &s;
    s = if let 0 = s {
        s
    } else {
        1
    };
}

fn ask(mut s: u8) {
    let r = &s;
    s = if ready(r) {
        s
    } else {
        1
    };
}
