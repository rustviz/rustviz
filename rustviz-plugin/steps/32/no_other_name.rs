#![allow(unused)]
fn ask() -> Option<String> { None }

fn quiet() {
    if let None = ask() {
    }
}

fn again() {
    match ask() {
        None => (),
        _ => (),
    }
}
