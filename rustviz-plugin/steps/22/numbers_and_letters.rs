#![allow(unused)]
fn take(s: String) {}

fn number(n: i8, s: String) {
    match n {
        -1 => take(s),
        12 => (),
        _ => take(s),
    }
    ()
}

fn letter(c: char, mut s: String, t: String) {
    match c {
        'λ' => s = t,
        '\n' => take(s),
        _ => (),
    }
    ()
}

fn byte(n: u8, s: String) {
    match n {
        b'#' => take(s),
        _ => (),
    }
}
