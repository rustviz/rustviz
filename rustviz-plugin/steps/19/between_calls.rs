#![allow(unused)]

fn take(s: String) {}
fn keep(s: String) -> String { s }
fn both(first: String, second: String) {}
fn send(point: (i32, i32)) {}
fn position() -> (i32, i32) { (2, 5) }

fn groceries() {
    take(String::from("x"));
    let mut list: Vec<String> = Vec::new();
    list.push(String::from("eggs"));
}

fn chain(s: String) {
    take(keep(s));
    take(keep(keep(String::from("x"))));
}

fn siblings() {
    both(String::from("a"), String::from("b"));
    send(position());
}

fn apart(s: String) {
    take(keep(
        keep(s)
    ));
}

fn delay(s: String, later: ()) -> String { s }
fn later(mut s: String) {
    take(delay(s, s = String::from("later")));
}

fn unused() {
    position();
    keep(String::from("a"));
}
