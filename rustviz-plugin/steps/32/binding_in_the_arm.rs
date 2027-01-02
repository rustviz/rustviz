#![allow(unused)]
fn get(s: String) -> Option<String> { Some(s) }
fn take(s: String) {}

fn first(s: String) {
    if let Some(x) = get(s) {
        take(x);
    }
}

fn second(s: String) {
    if let None = get(s) {}
}

fn third(s: String) {
    match get(s) {
        Some(x) => take(x),
        None => (),
    }
}

fn last(s: String) {
    match get(s) {
        None => (),
        _ => (),
    }
}
