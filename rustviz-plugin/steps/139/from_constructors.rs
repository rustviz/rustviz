#![allow(unused)]
enum Mail { Letter(String, String), Empty }

fn show(s: &String) {}
fn send(s: String) {}
fn note(n: &i32) {}
fn change(n: &mut i32) {}
fn wrap(x: Option<String>) -> Option<String> { x }

fn assemble(text: String) {
    if let Some(s) = Some(text) {
        send(s);
    }
}

fn keep(text: String) {
    match Some(text) {
        Some(ref s) => show(s),
        None => (),
    }
}

fn next(n: i32) {
    if let Some(ref mut x) = Some(n) {
        *x = 3;
        note(x);
    }
}

fn tested(n: i32) {
    if let Some(ref x) = Some(n) {
        note(x);
    }
}

fn take_one(a: String, b: String) {
    if let Mail::Letter(s, _) = Mail::Letter(
        a,
        b,
    ) {
        send(s);
    }
}

fn take_both(a: String, b: String) {
    if let Mail::Letter(s, t) = Mail::Letter(a, b) {
        send(t);
        send(s);
    }
}

fn grouped(text: String) {
    match ((Some(
        text,
    ))) {
        Some(x) => send(x),
        all => (),
    };
}

// The declaration of s precedes that of x in the text.
fn inside(text: String) {
    if let Some(s) = wrap({
        let x = Some(text);
        x
    }) {
        send(s);
    }
}

fn unit() {
    match None::<String> {
        Some(s) => send(s),
        _ => (),
    }
}

fn unused() {
    if let Some(ref mut n) = None { change(n); }
}

fn promoted() {
    if let Some(ref n) = Some(12) {
        note(n);
    }
}

fn literal() {
    if let Some(ref mut n) = Some(12) {
        change(n);
    }
}
