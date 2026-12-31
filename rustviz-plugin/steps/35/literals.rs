#![allow(unused)]

fn keep(x: &'static str) -> &'static str { x }
fn take(x: &'static str) {}

fn show() {
    keep("");
    let y = keep("one");
    take("two");
    println!("{y}");
}

fn send() -> &'static str {
    keep("three")
}
