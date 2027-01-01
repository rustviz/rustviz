#![allow(unused)]
fn get(s: String) -> Option<String> { Some(s) }
fn take(t: String) {}

fn first(s: String, t: String) {
    if let None = (
        get(s)
    ) {
        let book = t;
    } else {
        take(t);
    }
}

fn second(s: String, t: String) {
    (
        match (get(s)
        ) {
            None => { let book = t; }
            _ => take(t),
        }
    );
}
