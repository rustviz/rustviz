#![allow(unused)]

fn label(x: String) -> String {
    format!("{x}!")
}

fn replace(mut x: String) {
    x = format!("new {x}");
    format!("discarded");
}

fn consume(t: String, u: ()) {}
fn together(x: String, n: i32) {
    consume(format!("{x:?}"), {
        println!("{n}")
    });
}

macro_rules! wrapper {
    ($v:ident) => { println!("{}", $v) };
}
fn indirect(x: i32) {
    wrapper!(x);
}

fn expression(x: i32) {
    println!("{}", x + 1);
}
