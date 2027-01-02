#![allow(unused)]

fn corner() -> (i32, i32) { (0, 0) }
fn label(text: String, at: (i32, i32)) {}
fn pin(at: (i32, i32), text: String) {}
fn keep(s: String) -> String { s }
fn join(a: String, b: String) -> String { b }

fn different_widths() {
    label(String::from("start"), corner());
    pin(corner(), String::from("end"));
    label(keep(String::from("left")), corner());
}

fn columns(s: String, t: String) {
    label(s, corner());
    pin(corner(), t);
}

fn nested(s: String) {
    label(keep(s), corner());
    label(join(String::from("a"), String::from("b")), corner());
}

fn apart() {
    label({ String::from("start") }, corner());
}

fn same_name() {
    let text = join(join(String::from("a"), String::from("b")), String::from("c"));
}
