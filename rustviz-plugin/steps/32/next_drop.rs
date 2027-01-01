#![allow(unused)]
fn get(s: String) -> Option<String> { Some(s) }

fn either(c: bool, x: String, y: String, t: String) {
    if c {
        if let None = get(x) {
            let b = t;
        }
    } else {
        match get(y) {
            None => { let b = t; }
            _ => (),
        }
    }
}
