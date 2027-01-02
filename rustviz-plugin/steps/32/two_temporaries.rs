#![allow(unused)]
fn get(s: String) -> Option<String> { Some(s) }

fn within(s: String, t: String) {
    match get(s) {
        None => match get(t) {
            None => (),
            _ => (),
        },
        _ => (),
    }
}
