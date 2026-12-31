#![allow(unused)]
fn choose(n: u8, mut x: String) {
    let r = &x;
    match n {
        0 => change(&mut x),
        1 => take(x),
        2 => x.push_str("!"),
        _ => show(r),
    }
}

fn change(s: &mut String) {}
fn show(s: &String) {}
fn take(s: String) {}
