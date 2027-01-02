#![allow(unused)]

fn change(s: &mut String) {
    s.push_str(", world");
}

fn greeting() -> String {
    let mut s = String::from("hello");
    change(&mut s);
    s.push_str("!");
    s
}

fn repeat(text: &mut String, extra: &str) {
    text.push_str(extra);
    change(text);
    change(text);
}

fn two(left: &mut String, right: &mut String) {
    left.push_str("a");
    right.push_str("b");
}

fn together(x: &mut String, y: &mut String) {
    two(x, y);
}

fn distinct(mut x: String, mut y: String) {
    two(&mut x, &mut y);
}

fn blank() -> String {
    let mut message = String::new();
    message.push_str("hello");
    change(&mut message);
    message
}
