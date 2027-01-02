#![allow(unused)]

fn say(t: &str) {}

fn part(n: i32, a: String) {
    say(match n {
        0 => "none",
        _ => &a[1..],
    });
}

fn all(n: i32, a: String) {
    say(match n {
        0 => "none",
        _ => &a,
    });
}
