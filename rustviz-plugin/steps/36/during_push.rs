#![allow(unused)]

fn borrow(s: &String) -> &String { s }
fn read(s: &str) {}

fn prepare(mut s: String) {
    let first = borrow(&s);
    s.push_str({
        let inside = first;
        read(inside);
        "!"
    });
    let after = s.as_str();
    read(after);
}

fn repeat(mut s: String) {
    let left: &str = borrow(&s);
    s.push_str({
        read(left);
        "?"
    });
    let right: &str = borrow(&s);
    read(right);
}
