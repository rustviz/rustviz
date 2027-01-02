#![allow(unused)]

fn say(t: &str) {}

fn page(a: &String) -> &String { a }

fn choose(c: bool, a: String) {
    say(if c {
        page(&a)
    } else {
        "none"
    });
}
