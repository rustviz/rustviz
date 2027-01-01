#![allow(unused)]
fn take(x: String) {}
fn make() -> String { String::from("new") }

fn different(n: u8, x: String, y: String) {
    let z = match n {
        1 => x,
        0 => y,
        _ => make(),
    };
    take(z);
}

fn same(n: i8, x: String) {
    let z = match n {
        -1 => x,
        _ => x,
    };
    take(z);
}
