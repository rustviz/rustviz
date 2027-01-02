#![allow(unused)]
fn numbers(a: u8, b: u8) {}
fn both(s: &String, n: u8) {}

fn direct(c: bool, n: u8) {
    numbers(n, if c { 1 } else { 2 });
}

fn waiting(c: bool, s: String) {
    both(&s, if c { 1 } else { 2 });
}

fn receiver(c: bool, mut v: Vec<u8>) {
    v.push(match c { true => 1, _ => 2 });
}

fn sum(c: bool, n: u8) {
    numbers(n, 1 + if c { 1 } else { 2 });
}

fn separate(c: bool, s: String) {
    let n = if c { 1 } else { 2 };
    both(&s, n);
}
