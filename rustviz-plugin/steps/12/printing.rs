#![allow(unused)]

use std::println as report;

fn write(mut s: String, n: i32) {
    print!("{s}");
    println!("{} {}", n, n);
    eprint!("{s:?}");
    eprintln!("done");
    s = String::from("next");
}

fn blank() {
    println!();
    eprintln!();
    print!("");
}

fn qualified(x: i64) {
    std::println!("{x:x}");
    report!("again: {x}");
}
