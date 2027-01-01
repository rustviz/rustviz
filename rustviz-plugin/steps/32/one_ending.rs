#![allow(unused)]
fn take(s: String) {}
fn get(s: String) -> Option<String> { Some(s) }

fn second(s: String, t: String) {
    match get(s) {
        None => {
            let b = t;
        }
        _ => take(t),
    }
}
