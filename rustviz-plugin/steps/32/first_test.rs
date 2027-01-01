#![allow(unused)]
fn take(s: String) {}
fn get(s: String) -> Option<String> { Some(s) }

fn after(x: String, y: String) {
    match get(x) {
        None => take(y),
        _ => (),
    }
    ;
    ()
}
