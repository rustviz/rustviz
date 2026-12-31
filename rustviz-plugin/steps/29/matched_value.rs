#![allow(unused)]
fn make() -> String { String::from("new") }

fn selected(n: u8, mut s: String, t: String) {
    s = match n {
        1 => s,
        2 => t,
        _ => make(),
    };
}
