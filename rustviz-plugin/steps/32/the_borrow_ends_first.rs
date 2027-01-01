#![allow(unused)]
fn find(s: &String) -> Option<String> { None }
fn take(s: String) {}

fn read(mut s: String) {
    let r = &s;
    if let None = find(r) {
        take(s);
    }
}
