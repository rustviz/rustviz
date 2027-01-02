#![allow(unused)]

fn say(t: &str) {}

fn choose(c: bool, v: Vec<String>) {
    say(if c {
        &v[0]
    } else {
        "none"
    });
}
