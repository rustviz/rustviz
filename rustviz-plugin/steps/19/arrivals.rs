#![allow(unused)]

fn keep(s: String) -> String { s }
fn both(a: String, b: String) {}
fn full(a: String, b: String) -> String { a }
fn three(a: String, b: String, c: String) {}

fn tied(s: String) {
    both(String::from("Ada"), keep(s));
}

fn kept() {
    let name = full(String::from("Ada"), keep(String::from("King")));
}

fn middle(s: String) {
    three(String::from("Ada"), s, String::from("Lovelace"));
}

fn inner(mut names: Vec<String>) {
    names.push(full(String::from("Ada"), String::from("King")));
}

fn block() {
    both({ keep(String::from("a")) }, { String::from("b") });
}

fn fixed(x: String, y: String) {
    both(y, x);
}

fn chain() {
    both(keep(String::from("a")), keep(String::from("b")));
}

fn across(x: String) {
    both(x,
         String::from("b"));
}

fn one_pair() {
    both(String::from("a"), String::from("b"));
}

fn take(s: String) {}
fn relay() {
    take(keep(String::from("a")));
}

fn separate() {
    take(keep({ let k = 0; String::from("b") }));
}

fn mix() {
    take(full(String::from("a"),
              String::from("b")));
}

fn before_close() {
    take({ let k = 0; keep(String::from("b")) });
}
