#![allow(unused)]
fn ask() -> Option<String> { None }
fn wait() {}

fn first() {
    if let None = ask() {
    } else {
        wait();
    }
}

fn second() {
    match ask() {
        None => (),
        _ => wait(),
    }
}
