#![allow(unused)]

fn say(t: &str) {}

fn x(n: i32, name: &str) {
    say(match n {
        0 => "none",
        _ => name,
    });
}

fn braced(n: i32, name: &str) {
    say(match n {
        0 => { "none" }
        _ => { name }
    });
}
